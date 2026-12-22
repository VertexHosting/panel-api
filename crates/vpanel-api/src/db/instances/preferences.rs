use crate::db::Transaction;
use sqlx::PgPool;
use std::collections::HashMap;

pub type Names = HashMap<i64, HashMap<String, String>>;

pub async fn get_primary_application(
    pool: &PgPool,
    id: i64,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT application_id FROM instance_primary_applications WHERE instance_id=$1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

pub async fn set_primary_application(
    tx: &mut Transaction<'_>,
    id: i64,
    app: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO instance_primary_applications (instance_id, application_id)
         VALUES ($1, $2) ON CONFLICT (instance_id)
         DO UPDATE SET application_id = EXCLUDED.application_id",
    )
    .bind(id)
    .bind(app)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn remove_primary_application(
    tx: &mut Transaction<'_>,
    id: i64,
    app: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        DELETE FROM instance_primary_applications
        WHERE instance_id = $1
        AND application_id = $2
        "#
    )
        .bind(id)
        .bind(app)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub async fn list_allocation_names(pool: &PgPool, ids: &[i64]) -> Result<Names, sqlx::Error> {
    let rows = sqlx::query_as::<_, (i64, String, String)>(
        "SELECT instance_id, device_key, display_name
         FROM instance_allocation_names WHERE instance_id = ANY($1)",
    )
    .bind(ids)
    .fetch_all(pool)
    .await?;
    let mut names = Names::new();
    for (id, key, name) in rows {
        names.entry(id).or_default().insert(key, name);
    }
    Ok(names)
}

pub async fn set_allocation_display_name(
    tx: &mut Transaction<'_>,
    id: i64,
    name: &str,
    device: &str,
    display: &str,
) -> Result<(), sqlx::Error> {
    if display.is_empty() || display == name {
        sqlx::query("DELETE FROM instance_allocation_names WHERE instance_id=$1 AND device_key=$2")
            .bind(id)
            .bind(device)
            .execute(&mut **tx)
            .await?;
    } else {
        sqlx::query(
            "INSERT INTO instance_allocation_names (instance_id, forward_name, device_key, display_name)
             VALUES ($1, $2, $3, $4) ON CONFLICT (instance_id, forward_name)
             DO UPDATE SET device_key=EXCLUDED.device_key, display_name=EXCLUDED.display_name",
        )
        .bind(id)
        .bind(name)
        .bind(device)
        .bind(display)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}
