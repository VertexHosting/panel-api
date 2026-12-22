use crate::db::Transaction;
use sqlx::PgPool;
use std::collections::BTreeMap;

pub type Aliases = BTreeMap<String, String>;

pub async fn list_allocation_aliases(pool: &PgPool, node: i64) -> Result<Aliases, sqlx::Error> {
    let rows = sqlx::query_as::<_, (String, String)>(
        "SELECT host(listen_address), public_address
         FROM vnode_allocation_aliases WHERE vnode_id = $1",
    )
    .bind(node)
    .fetch_all(pool)
    .await?;

    Ok(rows.into_iter().collect())
}

pub async fn set_allocation_alias(
    tx: &mut Transaction<'_>,
    node: i64,
    listen: &str,
    public: Option<&str>,
) -> Result<(), sqlx::Error> {
    if let Some(address) = public {
        sqlx::query(
            "INSERT INTO vnode_allocation_aliases (vnode_id, listen_address, public_address)
             VALUES ($1, $2::text::inet, $3)
             ON CONFLICT (vnode_id, listen_address)
             DO UPDATE SET public_address = EXCLUDED.public_address",
        )
        .bind(node)
        .bind(listen)
        .bind(address)
        .execute(&mut **tx)
        .await?;
    } else {
        sqlx::query(
            "DELETE FROM vnode_allocation_aliases
             WHERE vnode_id = $1 AND listen_address = $2::text::inet",
        )
        .bind(node)
        .bind(listen)
        .execute(&mut **tx)
        .await?;
    }

    Ok(())
}
