use super::TransactionHandle;
use sqlx::PgPool;

#[derive(sqlx::FromRow)]
pub struct Verification {
    pub user_id: i64,
    pub email: String,
}

pub struct NewVerification<'a> {
    pub id: i64,
    pub user_id: i64,
    pub hash: &'a [u8],
    pub purpose: &'a str,
    pub email: &'a str,
    pub lifetime_seconds: i32,
}

pub async fn replace(
    transaction: &mut TransactionHandle<'_>,
    input: NewVerification<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO verification_tokens (id, user_id, token_hash, purpose, email, expires_at)
        VALUES ($1, $2, $3, $4, $5, NOW() + $6 * INTERVAL '1 second')
        ON CONFLICT (user_id, purpose) DO UPDATE
        SET id = EXCLUDED.id, token_hash = EXCLUDED.token_hash, email = EXCLUDED.email,
            created_at = NOW(), expires_at = EXCLUDED.expires_at
        "#,
    )
    .bind(input.id)
    .bind(input.user_id)
    .bind(input.hash)
    .bind(input.purpose)
    .bind(input.email)
    .bind(input.lifetime_seconds)
    .execute(&mut **transaction)
    .await?;

    Ok(())
}

pub async fn find(
    pool: &PgPool,
    hash: &[u8],
    purpose: &str,
) -> Result<Option<Verification>, sqlx::Error> {
    sqlx::query_as(
        "SELECT user_id, email FROM verification_tokens WHERE token_hash = $1 AND purpose = $2 AND expires_at > clock_timestamp()",
    )
    .bind(hash)
    .bind(purpose)
    .fetch_optional(pool)
    .await
}

pub async fn consume(
    transaction: &mut TransactionHandle<'_>,
    user_id: i64,
    hash: &[u8],
    purpose: &str,
) -> Result<Option<Verification>, sqlx::Error> {
    sqlx::query_as(
        r#"
        DELETE FROM verification_tokens
        WHERE user_id = $1 AND token_hash = $2 AND purpose = $3 AND expires_at > clock_timestamp()
        RETURNING user_id, email
        "#,
    )
    .bind(user_id)
    .bind(hash)
    .bind(purpose)
    .fetch_optional(&mut **transaction)
    .await
}

pub async fn delete_for_user(
    transaction: &mut TransactionHandle<'_>,
    user_id: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM verification_tokens WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut **transaction)
        .await?;

    Ok(())
}
