use super::TransactionHandle;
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
}

pub struct NewUser<'a> {
    pub id: i64,
    pub username: &'a str,
    pub name: &'a str,
    pub email: &'a str,
    pub password_hash: Option<&'a str>,
    pub accepted_tos_version: Option<&'a str>,
}

pub async fn by_email(pool: &PgPool, email: &str) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM users WHERE lower(email) = lower($1)")
        .bind(email)
        .fetch_optional(pool)
        .await
}

pub async fn by_id(pool: &PgPool, id: i64) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM users WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn lock(
    transaction: &mut TransactionHandle<'_>,
    id: i64,
) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM users WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut **transaction)
        .await
}

pub async fn create(
    transaction: &mut TransactionHandle<'_>,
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
    transaction: &mut TransactionHandle<'_>,
    id: i64,
    username: &str,
    name: &str,
) -> Result<User, sqlx::Error> {
    sqlx::query_as(
        "UPDATE users SET username = $2, name = $3, updated_at = NOW() WHERE id = $1 RETURNING *",
    )
    .bind(id)
    .bind(username)
    .bind(name)
    .fetch_one(&mut **transaction)
    .await
}

pub async fn set_password(
    transaction: &mut TransactionHandle<'_>,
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

pub async fn verify_email(
    transaction: &mut TransactionHandle<'_>,
    id: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET email_verified_at = NOW(), updated_at = NOW() WHERE id = $1")
        .bind(id)
        .execute(&mut **transaction)
        .await?;

    Ok(())
}

pub async fn set_email(
    transaction: &mut TransactionHandle<'_>,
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

pub async fn soft_delete(
    transaction: &mut TransactionHandle<'_>,
    id: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET deleted_at = NOW(), updated_at = NOW() WHERE id = $1")
        .bind(id)
        .execute(&mut **transaction)
        .await?;

    Ok(())
}

pub async fn hard_delete(
    transaction: &mut TransactionHandle<'_>,
    id: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(id)
        .execute(&mut **transaction)
        .await?;

    Ok(())
}

pub async fn lock_by_email(
    transaction: &mut TransactionHandle<'_>,
    email: &str,
) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM users WHERE lower(email) = lower($1) FOR UPDATE")
        .bind(email)
        .fetch_optional(&mut **transaction)
        .await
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

fn serialize_id<S: serde::Serializer>(id: &i64, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&id.to_string())
}

pub async fn directory(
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
