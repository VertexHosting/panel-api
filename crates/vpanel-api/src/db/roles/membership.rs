use crate::db::Transaction;
use chrono::{DateTime, Utc};
use sqlx::PgPool;

#[derive(sqlx::FromRow)]
pub struct Member {
    pub user_id: i64,
    pub username: String,
    pub name: String,
    pub assigned_by: Option<i64>,
    pub assigned_at: DateTime<Utc>,
}

pub async fn assign_role(
    transaction: &mut Transaction<'_>,
    user_id: i64,
    role_id: i64,
    assigned_by: Option<i64>,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        r#"
        INSERT INTO user_roles (user_id, role_id, assigned_by) VALUES ($1, $2, $3)
        ON CONFLICT (user_id, role_id) DO NOTHING
        "#,
    )
    .bind(user_id)
    .bind(role_id)
    .bind(assigned_by)
    .execute(&mut **transaction)
    .await?;

    Ok(result.rows_affected() == 1)
}

pub async fn revoke_role(
    transaction: &mut Transaction<'_>,
    user_id: i64,
    role_id: i64,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM user_roles WHERE user_id = $1 AND role_id = $2")
        .bind(user_id)
        .bind(role_id)
        .execute(&mut **transaction)
        .await?;

    Ok(result.rows_affected() == 1)
}

pub async fn list_role_members(
    pool: &PgPool,
    role_id: i64,
    before: Option<i64>,
    limit: i64,
    search: &str,
) -> Result<Vec<Member>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT user_roles.user_id, users.username, users.name, user_roles.assigned_by, user_roles.assigned_at
        FROM user_roles JOIN users ON users.id = user_roles.user_id
        WHERE role_id = $1 AND ($2::bigint IS NULL OR user_roles.user_id < $2)
            AND users.deleted_at IS NULL
            AND ($4 = '' OR strpos(lower(users.name), lower($4)) > 0
                OR strpos(lower(users.username), lower($4)) > 0)
        ORDER BY user_roles.user_id DESC LIMIT $3
        "#,
    )
    .bind(role_id)
    .bind(before)
    .bind(limit)
    .bind(search)
    .fetch_all(pool)
    .await
}

pub async fn list_everyone_members(
    pool: &PgPool,
    before: Option<i64>,
    limit: i64,
    search: &str,
) -> Result<Vec<Member>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT id AS user_id, username, name, NULL::bigint AS assigned_by, created_at AS assigned_at
        FROM users WHERE deleted_at IS NULL AND ($1::bigint IS NULL OR id < $1)
            AND ($3 = '' OR strpos(lower(name), lower($3)) > 0
                OR strpos(lower(username), lower($3)) > 0)
        ORDER BY id DESC LIMIT $2
        "#,
    )
    .bind(before)
    .bind(limit)
    .bind(search)
    .fetch_all(pool)
    .await
}
