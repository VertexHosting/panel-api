use super::TransactionHandle;
use chrono::{DateTime, Utc};
use sqlx::PgPool;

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
}

pub async fn accounts(
    pool: &PgPool,
    before: Option<i64>,
    limit: i64,
    search: &str,
    id: Option<i64>,
) -> Result<Vec<Account>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT id::text, username, name, email, email_verified_at, acc_disabled_at,
            password_hash IS NULL AS needs_setup, created_at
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
    tx: &mut TransactionHandle<'_>,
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

pub async fn set_disabled(
    tx: &mut TransactionHandle<'_>,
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

pub async fn clear_roles(tx: &mut TransactionHandle<'_>, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM user_roles WHERE user_id = $1")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
