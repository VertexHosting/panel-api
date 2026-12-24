use crate::db::{Transaction, panel_config::Appearance};
use chrono::{DateTime, Utc};
use sqlx::PgPool;

#[derive(sqlx::FromRow)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub name: String,
    pub email: String,
    pub password_hash: Option<String>,
    pub email_verified_at: Option<DateTime<Utc>>,
    pub acc_disabled_at: Option<DateTime<Utc>>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub accepted_tos_version: Option<String>,
    pub accepted_tos_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub use_gravatar: bool,
    pub appearance: Option<Appearance>,
    pub theme_id: Option<i64>,
    #[sqlx(skip)]
    pub profile_picture_url: Option<String>,
}

pub struct NewUser<'a> {
    pub id: i64,
    pub username: &'a str,
    pub name: &'a str,
    pub email: &'a str,
    pub password_hash: Option<&'a str>,
    pub accepted_tos_version: Option<&'a str>,
}

#[derive(sqlx::FromRow, serde::Serialize)]
pub struct DirectoryUser {
    #[serde(serialize_with = "serialize_id")]
    pub id: i64,
    pub username: String,
    pub name: String,
    pub email: String,
    pub acc_disabled_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assigned: Option<bool>,
}

#[derive(sqlx::FromRow, serde::Serialize)]
pub struct Account {
    pub id: String,
    pub username: String,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<DateTime<Utc>>,
    pub acc_disabled_at: Option<DateTime<Utc>>,
    pub needs_setup: bool,
    pub created_at: DateTime<Utc>,
    pub use_gravatar: bool,
    #[sqlx(skip)]
    pub profile_picture_url: Option<String>,
}

pub async fn get_user_by_email(pool: &PgPool, email: &str) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM users WHERE lower(email) = lower($1)")
        .bind(email)
        .fetch_optional(pool)
        .await
}

pub async fn get_user(pool: &PgPool, id: i64) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM users WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn lock_user(
    transaction: &mut Transaction<'_>,
    id: i64,
) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM users WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut **transaction)
        .await
}

pub async fn create_user(
    transaction: &mut Transaction<'_>,
    input: NewUser<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO users (id, username, name, email, password_hash, accepted_tos_version, accepted_tos_at)
        VALUES ($1, $2, $3, $4, $5, $6, CASE WHEN $6::text IS NULL THEN NULL ELSE NOW() END)
        "#,
    )
    .bind(input.id)
    .bind(input.username)
    .bind(input.name)
    .bind(input.email)
    .bind(input.password_hash)
    .bind(input.accepted_tos_version)
    .execute(&mut **transaction)
    .await?;

    Ok(())
}

pub async fn update_profile(
    transaction: &mut Transaction<'_>,
    id: i64,
    username: &str,
    name: &str,
    use_gravatar: bool,
) -> Result<User, sqlx::Error> {
    sqlx::query_as(
        "UPDATE users
        SET username = $2,
            name = $3,
            use_gravatar = $4,
            updated_at = NOW()
        WHERE id = $1 RETURNING *",
    )
    .bind(id)
    .bind(username)
    .bind(name)
    .bind(use_gravatar)
    .fetch_one(&mut **transaction)
    .await
}

pub async fn update_appearance(
    transaction: &mut Transaction<'_>,
    user_id: i64,
    appearance: Option<Appearance>,
    theme_id: Option<i64>,
) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as(
        "UPDATE users SET appearance = $2, theme_id = $3, updated_at = NOW()
         WHERE id = $1 AND deleted_at IS NULL AND acc_disabled_at IS NULL RETURNING *",
    )
    .bind(user_id)
    .bind(appearance)
    .bind(theme_id)
    .fetch_optional(&mut **transaction)
    .await
}

pub async fn clear_theme_preferences(
    transaction: &mut Transaction<'_>,
    theme_id: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET theme_id = NULL, appearance = NULL, updated_at = NOW() WHERE theme_id = $1")
        .bind(theme_id)
        .execute(&mut **transaction)
        .await?;
    Ok(())
}

pub async fn set_password(
    transaction: &mut Transaction<'_>,
    id: i64,
    hash: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET password_hash = $2, updated_at = NOW() WHERE id = $1")
        .bind(id)
        .bind(hash)
        .execute(&mut **transaction)
        .await?;

    Ok(())
}

pub async fn verify_email(transaction: &mut Transaction<'_>, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET email_verified_at = NOW(), updated_at = NOW() WHERE id = $1")
        .bind(id)
        .execute(&mut **transaction)
        .await?;

    Ok(())
}

pub async fn set_email(
    transaction: &mut Transaction<'_>,
    id: i64,
    email: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE users SET email = $2, email_verified_at = NOW(), updated_at = NOW() WHERE id = $1",
    )
    .bind(id)
    .bind(email)
    .execute(&mut **transaction)
    .await?;

    Ok(())
}

pub async fn soft_delete_user(
    transaction: &mut Transaction<'_>,
    id: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET deleted_at = NOW(), updated_at = NOW() WHERE id = $1")
        .bind(id)
        .execute(&mut **transaction)
        .await?;

    Ok(())
}

pub async fn hard_delete_user(
    transaction: &mut Transaction<'_>,
    id: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(id)
        .execute(&mut **transaction)
        .await?;

    Ok(())
}

pub async fn lock_user_by_email(
    transaction: &mut Transaction<'_>,
    email: &str,
) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM users WHERE lower(email) = lower($1) FOR UPDATE")
        .bind(email)
        .fetch_optional(&mut **transaction)
        .await
}

pub async fn search_users(
    pool: &PgPool,
    query: &str,
    limit: i64,
    role_id: Option<i64>,
) -> Result<Vec<DirectoryUser>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT id, username, name, email, acc_disabled_at,
            CASE WHEN $3::bigint IS NOT NULL THEN EXISTS (
                SELECT 1 FROM user_roles WHERE user_id = users.id AND role_id = $3
            ) END AS assigned
        FROM users
        WHERE deleted_at IS NULL AND acc_disabled_at IS NULL
            AND ($1 = '' OR strpos(lower(username), lower($1)) > 0
                OR strpos(lower(name), lower($1)) > 0
                OR strpos(lower(email), lower($1)) > 0)
        ORDER BY CASE WHEN $1 = '' THEN id END DESC, CASE
            WHEN lower($1) IN (lower(username), lower(email)) THEN 0
            WHEN lower(name) = lower($1) THEN 1
            WHEN starts_with(lower(username), lower($1))
                OR starts_with(lower(name), lower($1))
                OR starts_with(lower(email), lower($1)) THEN 2
            ELSE 3
        END, lower(name), username, id
        LIMIT $2
        "#,
    )
    .bind(query)
    .bind(limit)
    .bind(role_id)
    .fetch_all(pool)
    .await
}

pub async fn list_users(
    pool: &PgPool,
    before: Option<i64>,
    limit: i64,
    search: &str,
    id: Option<i64>,
) -> Result<Vec<Account>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT id::text, username, name, email, email_verified_at, acc_disabled_at,
            password_hash IS NULL AS needs_setup, created_at, use_gravatar
        FROM users
        WHERE deleted_at IS NULL AND ($1::bigint IS NULL OR users.id < $1)
          AND ($4::bigint IS NULL OR users.id = $4)
          AND ($3 = '' OR strpos(lower(username), lower($3)) > 0
            OR strpos(lower(name), lower($3)) > 0 OR strpos(lower(email), lower($3)) > 0)
        ORDER BY users.id DESC LIMIT $2
        "#,
    )
    .bind(before)
    .bind(limit)
    .bind(search)
    .bind(id)
    .fetch_all(pool)
    .await
}

pub async fn change_email(
    tx: &mut Transaction<'_>,
    id: i64,
    email: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE users SET email = $2, email_verified_at = NULL, updated_at = NOW() WHERE id = $1",
    )
    .bind(id)
    .bind(email)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn set_user_disabled(
    tx: &mut Transaction<'_>,
    id: i64,
    disabled: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE users SET acc_disabled_at = CASE WHEN $2 THEN NOW() END,
         acc_disabled_reason = NULL, updated_at = NOW() WHERE id = $1",
    )
    .bind(id)
    .bind(disabled)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn clear_user_roles(tx: &mut Transaction<'_>, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM user_roles WHERE user_id = $1")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

fn serialize_id<S: serde::Serializer>(id: &i64, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&id.to_string())
}
