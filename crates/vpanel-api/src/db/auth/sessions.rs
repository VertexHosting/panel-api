use super::TransactionHandle;
use chrono::{DateTime, Utc};
use sqlx::{Executor, PgPool, Postgres};

#[derive(Clone, sqlx::FromRow)]
pub struct Principal {
    pub user_id: i64,
    pub session_id: i64,
}

#[derive(sqlx::FromRow)]
pub struct Session {
    pub id: i64,
    pub created_from_ip: Option<String>,
    pub created_from_user_agent: Option<String>,
    pub last_used_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
pub struct IssuedSession {
    pub id: i64,
    pub expires_at: DateTime<Utc>,
}

pub struct NewSession<'a> {
    pub id: i64,
    pub user_id: i64,
    pub hash: &'a [u8],
    pub ip: Option<&'a str>,
    pub user_agent: Option<&'a str>,
}

pub async fn authenticate(pool: &PgPool, hash: &[u8]) -> Result<Option<Principal>, sqlx::Error> {
    // Do not write on every request; update activity at most once per minute.
    sqlx::query_as(
        r#"
        WITH active AS MATERIALIZED (
            SELECT session.id, session.user_id
            FROM session_tokens AS session
            JOIN users AS account ON account.id = session.user_id
            WHERE session.token_hash = $1 AND session.expires_at > NOW()
                AND account.deleted_at IS NULL AND account.acc_disabled_at IS NULL
                AND account.email_verified_at IS NOT NULL
        ), touched AS (
            UPDATE session_tokens SET last_used_at = NOW()
            WHERE id IN (SELECT id FROM active)
                AND last_used_at < NOW() - INTERVAL '1 minute'
        )
        SELECT user_id, id AS session_id FROM active
        "#,
    )
    .bind(hash)
    .fetch_optional(pool)
    .await
}

pub async fn create(
    transaction: &mut TransactionHandle<'_>,
    input: NewSession<'_>,
) -> Result<IssuedSession, sqlx::Error> {
    sqlx::query_as(
        r#"
        INSERT INTO session_tokens (id, user_id, token_hash, created_from_ip, created_from_user_agent)
        VALUES ($1, $2, $3, $4::text::inet, $5)
        RETURNING id, expires_at
        "#,
    )
    .bind(input.id)
    .bind(input.user_id)
    .bind(input.hash)
    .bind(input.ip)
    .bind(input.user_agent)
    .fetch_one(&mut **transaction)
    .await
}

pub async fn list<'e>(
    pool: impl Executor<'e, Database = Postgres>,
    user_id: i64,
) -> Result<Vec<Session>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT id, host(created_from_ip) AS created_from_ip, created_from_user_agent,
            last_used_at, created_at, expires_at
        FROM session_tokens
        WHERE user_id = $1 AND expires_at > NOW()
        ORDER BY last_used_at DESC, id DESC
        "#,
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
}

pub async fn delete_one<'e>(
    pool: impl Executor<'e, Database = Postgres>,
    user_id: i64,
    session_id: i64,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM session_tokens WHERE user_id = $1 AND id = $2")
        .bind(user_id)
        .bind(session_id)
        .execute(pool)
        .await?;

    Ok(result.rows_affected() == 1)
}

pub async fn delete_all(
    transaction: &mut TransactionHandle<'_>,
    user_id: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM session_tokens WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut **transaction)
        .await?;

    Ok(())
}

/// Keep at most 19 existing sessions before login creates the twentieth.
pub async fn prune(
    transaction: &mut TransactionHandle<'_>,
    user_id: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        DELETE FROM session_tokens
        WHERE user_id = $1 AND (
            expires_at <= clock_timestamp()
            OR id IN (
                SELECT id FROM session_tokens
                WHERE user_id = $1 AND expires_at > clock_timestamp()
                ORDER BY last_used_at DESC, id DESC
                OFFSET 19
            )
        )
        "#,
    )
    .bind(user_id)
    .execute(&mut **transaction)
    .await?;

    Ok(())
}
