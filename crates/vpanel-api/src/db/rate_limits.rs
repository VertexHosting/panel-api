use sqlx::PgPool;

pub async fn consume_rate_limit(
    pool: &PgPool,
    key: &[u8],
    maximum: i32,
    window_seconds: i32,
) -> Result<bool, sqlx::Error> {
    // Bound opportunistic cleanup so expired keys cannot accumulate indefinitely.
    sqlx::query(
        r#"
        DELETE FROM auth_rate_limits WHERE expires_at <= clock_timestamp() AND key_hash IN (
            SELECT key_hash FROM auth_rate_limits WHERE expires_at <= NOW() LIMIT 128
        )
        "#,
    )
    .execute(pool)
    .await?;

    sqlx::query_scalar(
        r#"
        INSERT INTO auth_rate_limits (key_hash, attempts, expires_at)
        VALUES ($1, 1, NOW() + $3 * INTERVAL '1 second')
        ON CONFLICT (key_hash) DO UPDATE
        SET attempts = CASE WHEN auth_rate_limits.expires_at <= NOW() THEN 1
                ELSE LEAST(auth_rate_limits.attempts + 1, $2 + 1) END,
            expires_at = CASE WHEN auth_rate_limits.expires_at <= NOW() THEN EXCLUDED.expires_at
                ELSE auth_rate_limits.expires_at END
        RETURNING attempts <= $2
        "#,
    )
    .bind(key)
    .bind(maximum)
    .bind(window_seconds)
    .fetch_one(pool)
    .await
}
