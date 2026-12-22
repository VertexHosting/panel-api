use super::Transaction;
use sqlx::PgPool;

#[derive(sqlx::FromRow)]
pub struct Verification {
    pub user_id: i64,
    pub email: String,
    pub login_ip: Option<String>,
}

pub struct NewVerification<'a> {
    pub id: i64,
    pub user_id: i64,
    pub hash: &'a [u8],
    pub purpose: &'a str,
    pub email: &'a str,
    pub login_ip: Option<&'a str>,
    pub lifetime_seconds: i32,
}

pub async fn replace_verification_token(
    transaction: &mut Transaction<'_>,
    input: NewVerification<'_>,
) -> Result<bool, sqlx::Error> {
    // Rapid login retries must not invalidate an email that is still in transit.
    let result = sqlx::query(
        r#"
        INSERT INTO verification_tokens (id, user_id, token_hash, purpose, email, expires_at, login_ip)
        VALUES ($1, $2, $3, $4, $5, NOW() + $6 * INTERVAL '1 second', $7::text::inet)
        ON CONFLICT (user_id, purpose) DO UPDATE
        SET id = EXCLUDED.id, token_hash = EXCLUDED.token_hash, email = EXCLUDED.email,
            created_at = NOW(), expires_at = EXCLUDED.expires_at, login_ip = EXCLUDED.login_ip
        WHERE EXCLUDED.purpose <> 'verify_ip'
           OR verification_tokens.created_at <= NOW() - INTERVAL '1 minute'
           OR verification_tokens.expires_at <= NOW()
        "#,
    )
    .bind(input.id)
    .bind(input.user_id)
    .bind(input.hash)
    .bind(input.purpose)
    .bind(input.email)
    .bind(input.lifetime_seconds)
    .bind(input.login_ip)
    .execute(&mut **transaction)
    .await?;

    Ok(result.rows_affected() == 1)
}

pub async fn find_verification_token(
    pool: &PgPool,
    hash: &[u8],
    purpose: &str,
) -> Result<Option<Verification>, sqlx::Error> {
    sqlx::query_as(
        "SELECT user_id, email, host(login_ip) AS login_ip FROM verification_tokens
         WHERE token_hash = $1 AND purpose = $2 AND expires_at > clock_timestamp()",
    )
    .bind(hash)
    .bind(purpose)
    .fetch_optional(pool)
    .await
}

pub async fn consume_verification_token(
    transaction: &mut Transaction<'_>,
    user_id: i64,
    hash: &[u8],
    purpose: &str,
) -> Result<Option<Verification>, sqlx::Error> {
    sqlx::query_as(
        r#"
        DELETE FROM verification_tokens
        WHERE user_id = $1 AND token_hash = $2 AND purpose = $3 AND expires_at > clock_timestamp()
        RETURNING user_id, email, host(login_ip) AS login_ip
        "#,
    )
    .bind(user_id)
    .bind(hash)
    .bind(purpose)
    .fetch_optional(&mut **transaction)
    .await
}

pub async fn delete_user_verification_tokens(
    transaction: &mut Transaction<'_>,
    user_id: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM verification_tokens WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut **transaction)
        .await?;

    Ok(())
}
