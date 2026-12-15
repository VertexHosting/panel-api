use super::Location;
use crate::db::Transaction;

pub struct Input<'a> {
    pub label: &'a str,
    pub description: Option<&'a str>,
    pub color_hex: Option<&'a str>,
    pub slug: &'a str,
}

pub async fn create(
    transaction: &mut Transaction<'_>,
    id: i64,
    actor_id: i64,
    input: Input<'_>,
) -> Result<Location, sqlx::Error> {
    sqlx::query_as(
        "INSERT INTO vnode_locations (id, label, description, color_hex, slug, created_by)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id,
            label,
            description,
            color_hex,
            slug,
            created_by,
            created_at,
            updated_at",
    )
    .bind(id)
    .bind(input.label)
    .bind(input.description)
    .bind(input.color_hex)
    .bind(input.slug)
    .bind(actor_id)
    .fetch_one(&mut **transaction)
    .await
}

pub async fn update(
    transaction: &mut Transaction<'_>,
    id: i64,
    input: Input<'_>,
) -> Result<Location, sqlx::Error> {
    sqlx::query_as(
        "UPDATE vnode_locations SET label = $2, description = $3, color_hex = $4, slug = $5, updated_at = NOW()
         WHERE id = $1 RETURNING id,
            label,
            description,
            color_hex,
            slug,
            created_by,
            created_at,
            updated_at",
    )
    .bind(id).bind(input.label).bind(input.description).bind(input.color_hex).bind(input.slug)
    .fetch_one(&mut **transaction).await
}

pub async fn delete(transaction: &mut Transaction<'_>, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM vnode_locations WHERE id = $1")
        .bind(id)
        .execute(&mut **transaction)
        .await?;

    Ok(())
}

pub async fn exists(transaction: &mut Transaction<'_>, id: i64) -> Result<bool, sqlx::Error> {
    let found: Option<i64> =
        sqlx::query_scalar("SELECT id FROM vnode_locations WHERE id = $1 FOR KEY SHARE")
            .bind(id)
            .fetch_optional(&mut **transaction)
            .await?;

    Ok(found.is_some())
}
