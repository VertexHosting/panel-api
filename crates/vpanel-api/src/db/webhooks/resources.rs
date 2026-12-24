use crate::webhooks::events::EventFilter;
use sqlx::PgPool;

#[derive(sqlx::FromRow)]
pub struct Resource {
    pub id: i64,
    pub name: String,
    #[sqlx(default)]
    pub vnode_id: Option<i64>,
}

// The picker and the labels on existing subscriptions use the same projections.
// Only static SELECTs participate. IDs from subscriptions are always parameters.
pub async fn list_resources(
    pool: &PgPool,
    filter: EventFilter,
    before: Option<i64>,
    limit: i64,
    ids: Option<&[i64]>,
) -> Result<Vec<Resource>, sqlx::Error> {
    macro_rules! resources {
        ($select:literal) => {
            concat!(
                "SELECT * FROM (",
                $select,
                ") AS resources
                WHERE ($1::bigint IS NULL OR id < $1)
                AND ($2::bigint[] IS NULL OR id = ANY($2))
                ORDER BY id DESC LIMIT $3"
            )
        };
    }

    let query = match filter {
        EventFilter::InstanceId => resources!("SELECT id, name, vnode_id FROM instances"),
        EventFilter::VNodeId => resources!("SELECT id, label AS name FROM vnodes"),
        EventFilter::LocationId => resources!("SELECT id, label AS name FROM vnode_locations"),
        EventFilter::RoleId => resources!("SELECT id, name FROM roles"),
        EventFilter::UserId => resources!(
            "SELECT id, name || ' (@' || username || ')' AS name FROM users WHERE deleted_at IS NULL"
        ),
        EventFilter::WorkspaceId => resources!("SELECT id, name FROM workspaces"),
        EventFilter::BlueprintId => {
            resources!("SELECT id, name || ' · ' || version AS name FROM blueprints")
        }
        EventFilter::ThemeId => {
            resources!("SELECT id, name || ' · ' || version AS name FROM themes")
        }
        EventFilter::ExtensionId => {
            resources!("SELECT id, COALESCE(manifest->>'name', slug) AS name FROM extensions")
        }
        EventFilter::PresetId => resources!("SELECT id, name FROM vpanel_config"),
        EventFilter::WebhookId => resources!("SELECT id, name FROM webhooks"),
        EventFilter::Path | EventFilter::ApplicationId => return Ok(Vec::new()),
    };
    sqlx::query_as(query)
        .bind(before)
        .bind(ids)
        .bind(limit)
        .fetch_all(pool)
        .await
}
