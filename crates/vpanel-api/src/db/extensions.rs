use super::Transaction;
use crate::services::extensions::package::Package;
use serde::Serialize;
use serde_json::Value;
use sqlx::{PgPool, types::Json};

#[derive(sqlx::FromRow, Serialize)]
pub struct ExtensionSummary {
    id: String,
    revision: String,
    manifest: Value,
    enabled: bool,
    all_users: bool,
    user_ids: Vec<String>,
    members: Value,
    api_url: Option<String>,
    has_secret: bool,
    sha256: String,
    size_bytes: i32,
}

#[derive(sqlx::FromRow)]
pub struct Installation {
    pub slug: String,
    pub enabled: bool,
    pub revision: i64,
    pub api_url: Option<String>,
    pub has_secret: bool,
}

#[derive(sqlx::FromRow)]
pub struct EditorSource {
    pub revision: String,
    pub enabled: bool,
    pub package: Vec<u8>,
}

#[derive(sqlx::FromRow)]
pub struct ExtensionAsset {
    pub content: Vec<u8>,
    pub api_url: Option<String>,
}

#[derive(sqlx::FromRow)]
pub struct Redemption {
    pub user_id: i64,
    pub session_id: i64,
    pub instance_id: Option<i64>,
}

pub async fn list_extensions(
    pool: &PgPool,
    show_names: bool,
) -> Result<Vec<ExtensionSummary>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id::text, revision::text, manifest, enabled, all_users, api_url,
            secret_hash IS NOT NULL AS has_secret, sha256, octet_length(package) AS size_bytes,
            audience.user_ids, audience.members
         FROM extensions e
         CROSS JOIN LATERAL (
            SELECT COALESCE(array_agg(u.id::text ORDER BY u.id), '{}') AS user_ids,
                COALESCE(jsonb_agg(jsonb_build_object('id', u.id::text, 'name', u.name, 'username', u.username)
                    ORDER BY u.id) FILTER (WHERE $1), '[]') AS members
            FROM extension_users g JOIN users u ON u.id = g.user_id
            WHERE g.extension_id = e.id AND u.deleted_at IS NULL
         ) audience ORDER BY slug",
    )
    .bind(show_names)
    .fetch_all(pool)
    .await
}

pub async fn download_extension(pool: &PgPool, id: i64) -> Result<Option<Vec<u8>>, sqlx::Error> {
    sqlx::query_scalar("SELECT package FROM extensions WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

// Always open the bytes and their replacement revision from the same snapshot.
pub async fn get_extension_source(
    pool: &PgPool,
    id: i64,
) -> Result<Option<EditorSource>, sqlx::Error> {
    sqlx::query_as("SELECT revision::text, enabled, package FROM extensions WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn preview_extension_draft(
    tx: &mut Transaction<'_>,
    session: i64,
    hash: &[u8],
    package: &Package,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM extension_preview_assets WHERE session_id = $1 OR expires_at <= now()",
    )
    .bind(session)
    .execute(&mut **tx)
    .await?;
    let (paths, contents): (Vec<_>, Vec<_>) = package
        .files
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .unzip();
    sqlx::query(
        "INSERT INTO extension_preview_assets (session_id, token_hash, path, content, expires_at)
         SELECT $1, $2, path, content, now() + interval '10 minutes'
         FROM unnest($3::text[], $4::bytea[]) AS files(path, content)",
    )
    .bind(session)
    .bind(hash)
    .bind(paths)
    .bind(contents)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn get_extension_preview_asset(
    pool: &PgPool,
    hash: &[u8],
    path: &str,
) -> Result<Option<ExtensionAsset>, sqlx::Error> {
    sqlx::query_as(
        "SELECT p.content, NULL::text AS api_url FROM extension_preview_assets p
         JOIN session_tokens s ON s.id = p.session_id AND s.expires_at > now() AND s.api_key_name IS NULL
         JOIN users u ON u.id = s.user_id AND u.deleted_at IS NULL AND u.acc_disabled_at IS NULL AND u.email_verified_at IS NOT NULL
         WHERE p.token_hash = $1 AND p.path = $2 AND p.expires_at > now()",
    ).bind(hash).bind(path).fetch_optional(pool).await
}

pub async fn lock_extension(
    tx: &mut Transaction<'_>,
    id: i64,
) -> Result<Option<Installation>, sqlx::Error> {
    sqlx::query_as("SELECT slug, enabled, revision, api_url, secret_hash IS NOT NULL AS has_secret FROM extensions WHERE id = $1 FOR UPDATE")
        .bind(id).fetch_optional(&mut **tx).await
}

pub async fn store_extension(
    tx: &mut Transaction<'_>,
    id: i64,
    package: &Package,
    bytes: &[u8],
    sha256: &str,
    replace: bool,
) -> Result<(), sqlx::Error> {
    if replace {
        sqlx::query("DELETE FROM extension_assets WHERE extension_id = $1")
            .bind(id)
            .execute(&mut **tx)
            .await?;
        sqlx::query("UPDATE extensions SET manifest = $2, package = $3, sha256 = $4, enabled = false WHERE id = $1")
            .bind(id)
            .bind(Json(&package.manifest))
            .bind(bytes)
            .bind(sha256)
            .execute(&mut **tx)
            .await?;
    } else {
        sqlx::query("INSERT INTO extensions (id, revision, manifest, package, sha256, slug) VALUES ($1, $1, $2, $3, $4, $5)")
            .bind(id)
            .bind(Json(&package.manifest))
            .bind(bytes)
            .bind(sha256)
            .bind(&package.manifest.id)
            .execute(&mut **tx)
            .await?;
    }

    // Insert all files in one round trip while the admin transaction holds the role lock.
    let (paths, contents): (Vec<_>, Vec<_>) = package
        .files
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice()))
        .unzip();
    sqlx::query(
        "INSERT INTO extension_assets (extension_id, path, content)
         SELECT $1, path, content FROM unnest($2::text[], $3::bytea[]) AS files(path, content)",
    )
    .bind(id)
    .bind(paths)
    .bind(contents)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn configure_extension(
    tx: &mut Transaction<'_>,
    id: i64,
    enabled: bool,
    all_users: bool,
    users: &[i64],
    url: Option<&str>,
) -> Result<bool, sqlx::Error> {
    sqlx::query(
        "UPDATE extensions SET enabled = $2, all_users = $3, api_url = $4,
            secret_hash = CASE WHEN api_url = $4 THEN secret_hash END WHERE id = $1",
    )
    .bind(id)
    .bind(enabled)
    .bind(all_users)
    .bind(url)
    .execute(&mut **tx)
    .await?;
    sqlx::query("DELETE FROM extension_users WHERE extension_id = $1")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    let inserted = sqlx::query(
        "INSERT INTO extension_users (extension_id, user_id)
         SELECT $1, id FROM users WHERE id = ANY($2) AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(users)
    .execute(&mut **tx)
    .await?;
    Ok(inserted.rows_affected() == users.len() as u64)
}

pub async fn rotate_extension_secret(
    tx: &mut Transaction<'_>,
    id: i64,
    hash: &[u8],
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE extensions SET secret_hash = $2 WHERE id = $1")
        .bind(id)
        .bind(hash)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub async fn invalidate_extension_tickets(
    tx: &mut Transaction<'_>,
    id: i64,
    revision: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE extensions SET revision = $2, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(revision)
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM extension_tickets WHERE extension_id = $1")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub async fn invalidate_host_tickets(
    tx: &mut Transaction<'_>,
    revision: i64,
) -> Result<(), sqlx::Error> {
    // Wait for in-flight launches before revoking their tickets. A changed revision
    // also tells open panels to reload their frames on the next registry refresh.
    sqlx::query("UPDATE extensions SET revision = $1, updated_at = now() WHERE enabled")
        .bind(revision)
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM extension_tickets")
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM extension_preview_assets")
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub async fn delete_extension(tx: &mut Transaction<'_>, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM extensions WHERE id = $1")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub async fn list_available_extensions(
    pool: &PgPool,
    user: i64,
) -> Result<Vec<Value>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT manifest || jsonb_build_object('revision', revision::text, 'api_url', api_url)
         FROM extensions e WHERE enabled AND (all_users OR EXISTS
            (SELECT FROM extension_users WHERE extension_id = e.id AND user_id = $1))
         ORDER BY slug",
    )
    .bind(user)
    .fetch_all(pool)
    .await
}

pub async fn lock_available_extension_id(
    tx: &mut Transaction<'_>,
    slug: &str,
    revision: i64,
    user: i64,
    code: bool,
    instance: bool,
) -> Result<Option<i64>, sqlx::Error> {
    // Hold a shared lock through issuance. A concurrent admin edit invalidates outstanding tickets.
    sqlx::query_scalar(
        "SELECT id FROM extensions e WHERE slug = $1 AND revision = $2 AND enabled
            AND (all_users OR EXISTS (SELECT FROM extension_users WHERE extension_id = e.id AND user_id = $3))
            AND (NOT $4 OR secret_hash IS NOT NULL)
            AND (NOT $5 OR EXISTS (
                SELECT FROM jsonb_array_elements(manifest->'slots') AS item
                WHERE item->>'slot' IN ('instance.actions', 'instance.overview')
            ))
         FOR SHARE",
    )
    .bind(slug)
    .bind(revision)
    .bind(user)
    .bind(code)
    .bind(instance)
    .fetch_optional(&mut **tx)
    .await
}

pub async fn issue_extension_ticket(
    tx: &mut Transaction<'_>,
    id: i64,
    session: i64,
    instance: Option<i64>,
    hash: &[u8],
    kind: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM extension_tickets WHERE expires_at <= now()")
        .execute(&mut **tx)
        .await?;
    sqlx::query("INSERT INTO extension_tickets (extension_id, session_id, instance_id, token_hash, kind, expires_at)
        VALUES ($1, $2, $3, $4, $5, now() + CASE WHEN $5 = 'frame' THEN interval '1 hour' ELSE interval '60 seconds' END)")
        .bind(id).bind(session).bind(instance).bind(hash).bind(kind).execute(&mut **tx).await?;
    Ok(())
}

pub async fn get_extension_asset(
    pool: &PgPool,
    hash: &[u8],
    path: &str,
) -> Result<Option<ExtensionAsset>, sqlx::Error> {
    sqlx::query_as(
        "SELECT a.content, e.api_url FROM extension_tickets t
         JOIN extensions e ON e.id = t.extension_id AND e.enabled
         JOIN extension_assets a ON a.extension_id = e.id AND a.path = $2
         JOIN session_tokens s ON s.id = t.session_id AND s.expires_at > now()
         JOIN users u ON u.id = s.user_id AND u.deleted_at IS NULL AND u.acc_disabled_at IS NULL AND u.email_verified_at IS NOT NULL
         WHERE t.token_hash = $1 AND t.kind = 'frame' AND t.expires_at > now()
           AND (e.all_users OR EXISTS (SELECT FROM extension_users WHERE extension_id = e.id AND user_id = u.id))",
    ).bind(hash).bind(path).fetch_optional(pool).await
}

pub async fn redeem_extension_ticket(
    tx: &mut Transaction<'_>,
    slug: &str,
    secret: &[u8],
    code: &[u8],
) -> Result<Option<Redemption>, sqlx::Error> {
    sqlx::query_as(
        "DELETE FROM extension_tickets t USING extensions e, session_tokens s
         WHERE t.extension_id = e.id AND e.slug = $1 AND e.enabled AND e.secret_hash = $2
           AND t.token_hash = $3 AND t.kind = 'code' AND t.expires_at > clock_timestamp()
           AND s.id = t.session_id AND s.api_key_name IS NULL
           AND (e.all_users OR EXISTS (SELECT FROM extension_users WHERE extension_id = e.id AND user_id = s.user_id))
         RETURNING s.user_id, t.session_id, t.instance_id",
    ).bind(slug).bind(secret).bind(code).fetch_optional(&mut **tx).await
}
