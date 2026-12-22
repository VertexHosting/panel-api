use sqlx::PgPool;

#[derive(sqlx::FromRow)]
pub struct Lease {
    pub worker_id: i16,
    pub owner_id: String,
    pub start_ms: i64,
    pub reserved_until_ms: i64,
}

pub async fn acquire_worker_id(pool: &PgPool) -> Result<Option<Lease>, sqlx::Error> {
    sqlx::query_as(
        r#"
        WITH candidate AS (
            SELECT
                worker_id,
                reserved_until_ms AS previous_until_ms
            FROM snowflake_worker_leases
            WHERE expires_at <= clock_timestamp()
                AND reserved_until_ms < floor(extract(epoch FROM clock_timestamp()) * 1000)::bigint
            ORDER BY random()
            LIMIT 1
            FOR UPDATE SKIP LOCKED
        ), stamp AS MATERIALIZED (
            SELECT floor(extract(epoch FROM clock_timestamp()) * 1000)::bigint AS ms
        )
        UPDATE snowflake_worker_leases AS lease
        SET
            owner_id = gen_random_uuid(),
            expires_at = clock_timestamp() + INTERVAL '60 seconds',
            reserved_until_ms = GREATEST(candidate.previous_until_ms + 1, stamp.ms) + 60000
        FROM candidate, stamp
        WHERE lease.worker_id = candidate.worker_id
        RETURNING
            lease.worker_id,
            lease.owner_id::text,
            GREATEST(candidate.previous_until_ms + 1, stamp.ms) AS start_ms,
            lease.reserved_until_ms
        "#,
    )
    .fetch_optional(pool)
    .await
}

pub async fn renew_worker_id(
    pool: &PgPool,
    worker_id: i16,
    owner_id: &str,
) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar(
        r#"
        UPDATE snowflake_worker_leases
        SET
            expires_at = clock_timestamp() + INTERVAL '60 seconds',
            reserved_until_ms = GREATEST(
                reserved_until_ms,
                floor(extract(epoch FROM clock_timestamp()) * 1000)::bigint + 60000
            )
        WHERE worker_id = $1
            AND owner_id = $2::text::uuid
            AND expires_at > clock_timestamp()
        RETURNING reserved_until_ms
        "#,
    )
    .bind(worker_id)
    .bind(owner_id)
    .fetch_optional(pool)
    .await
}

pub async fn release_worker_id(
    pool: &PgPool,
    worker_id: i16,
    owner_id: &str,
) -> Result<(), sqlx::Error> {
    // Preserve the timestamp reservation across shutdown and worker reuse.
    sqlx::query(
        r#"
        UPDATE snowflake_worker_leases
        SET
            owner_id = NULL,
            expires_at = '-infinity'
        WHERE worker_id = $1
            AND owner_id = $2::text::uuid
        "#,
    )
    .bind(worker_id)
    .bind(owner_id)
    .execute(pool)
    .await?;

    Ok(())
}
