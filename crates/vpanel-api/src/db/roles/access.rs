use crate::db::Transaction;

// One transaction lock serializes hierarchy, membership and protected-account mutations.
const ACCESS_LOCK: i64 = 0x5650_414E_524F_4C45;

pub async fn lock_access(transaction: &mut Transaction<'_>) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(ACCESS_LOCK)
        .execute(&mut **transaction)
        .await?;

    Ok(())
}

pub async fn active_scope(
    transaction: &mut Transaction<'_>,
    user_id: i64,
    session_id: i64,
) -> Result<Option<crate::db::sessions::TokenScope>, sqlx::Error> {
    sqlx::query_as(
        r#"
            SELECT session.key_permissions, session.key_instance_permissions
            FROM session_tokens AS session
            JOIN users AS account ON account.id = session.user_id
            WHERE session.id = $1 AND session.user_id = $2 AND session.expires_at > clock_timestamp()
                AND account.deleted_at IS NULL AND account.acc_disabled_at IS NULL
                AND account.email_verified_at IS NOT NULL
        "#,
    )
    .bind(session_id)
    .bind(user_id)
    .fetch_optional(&mut **transaction)
    .await
}

pub async fn is_owner(
    transaction: &mut Transaction<'_>,
    user_id: i64,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        r#"
        SELECT EXISTS (
            SELECT 1 FROM user_roles
            JOIN roles ON roles.id = user_roles.role_id
            WHERE user_roles.user_id = $1 AND roles.kind = 'owner'
        )
        "#,
    )
    .bind(user_id)
    .fetch_one(&mut **transaction)
    .await
}
