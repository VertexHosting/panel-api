use crate::db::Transaction;
use sqlx::PgPool;

#[derive(sqlx::FromRow)]
pub struct Candidate {
    pub id: i64,
    pub location_id: i64,
    pub label: String,
    pub load_offset: i16,
    pub updated_at: chrono::DateTime<chrono::Utc>,
    pub hold_id: Option<i64>,
    pub remote_id: Option<String>,
}

// Read the hold before checking capacity. A concurrent claim after this snapshot
// will fail the compare-and-set below, even across different API replicas.
pub async fn list_placement_candidates(
    pool: &PgPool,
    location: i64,
    expected: Option<i64>,
) -> Result<Vec<Candidate>, sqlx::Error> {
    sqlx::query_as(
        "SELECT n.id, n.location_id, n.label, n.load_offset, n.updated_at,
                h.instance_id AS hold_id, i.remote_id
         FROM vnodes n
         JOIN vnode_locations l ON l.id = n.location_id
         LEFT JOIN vnode_placement_holds h ON h.vnode_id = n.id AND h.expires_at > now()
         LEFT JOIN instances i ON i.id = h.instance_id AND i.vnode_id = n.id
         WHERE n.location_id = $1 AND NOT n.maintenance_mode
           AND l.accepts_deployments AND n.accepts_deployments
           AND ($2::bigint IS NULL OR n.id = $2)
           AND (h.instance_id IS NULL OR i.remote_id IS NOT NULL)",
    )
    .bind(location)
    .bind(expected)
    .fetch_all(pool)
    .await
}

// Only replace a hold whose guest we saw in the capacity sample. An ambiguous
// submission or a crashed API replica leaves a bounded cooldown on this node.
pub async fn claim_placement(
    tx: &mut Transaction<'_>,
    node: i64,
    instance: i64,
    observed: Option<i64>,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "INSERT INTO vnode_placement_holds AS h (vnode_id, instance_id, expires_at)
         VALUES ($1, $2, clock_timestamp() + interval '3 minutes')
         ON CONFLICT (vnode_id) DO UPDATE
         SET instance_id = EXCLUDED.instance_id, expires_at = EXCLUDED.expires_at
         WHERE h.expires_at <= clock_timestamp() OR h.instance_id = $3",
    )
    .bind(node)
    .bind(instance)
    .bind(observed)
    .execute(&mut **tx)
    .await?;
    Ok(result.rows_affected() == 1)
}

pub async fn release_placement(pool: &PgPool, node: i64, instance: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM vnode_placement_holds WHERE vnode_id = $1 AND instance_id = $2")
        .bind(node)
        .bind(instance)
        .execute(pool)
        .await?;
    Ok(())
}
