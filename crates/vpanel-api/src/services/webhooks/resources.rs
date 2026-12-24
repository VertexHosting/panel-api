use super::{Subscription, WebhookService};
use crate::{
    db::webhooks::resources::{self, Resource},
    permissions::Permission,
    services::{access::Actor, context::ServiceError},
    webhooks::events::EventFilter,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;

impl WebhookService {
    pub async fn list_resources(
        &self,
        actor: &Actor,
        filter: EventFilter,
        before: Option<i64>,
        limit: i64,
    ) -> Result<Vec<Resource>, ServiceError> {
        Self::require_resource_view(actor, filter)?;
        let mut rows =
            resources::list_resources(self.context.pool(), filter, before, limit, None).await?;
        if actor.require(Permission::VNodesView).is_err() {
            for row in &mut rows {
                row.vnode_id = None;
            }
        }
        Ok(rows)
    }

    // One lookup per resource kind on the current page. Never contact vNodes
    // just to render a subscription list, even if a selected app is offline.
    pub async fn subscription_labels(
        &self,
        actor: &Actor,
        rows: &[Subscription],
    ) -> Result<Value, ServiceError> {
        let mut groups: HashMap<EventFilter, Vec<i64>> = HashMap::new();
        for row in rows {
            let Some(filters) = row.filters.as_object() else {
                continue;
            };
            for (key, value) in filters {
                let Ok(filter) = EventFilter::deserialize(Value::String(key.clone())) else {
                    continue;
                };
                if Self::require_resource_view(actor, filter).is_err() {
                    continue;
                }
                if let Some(id) = value.as_str().and_then(|v| v.parse().ok()) {
                    groups.entry(filter).or_default().push(id);
                }
            }
        }

        let mut labels = json!({});
        for (filter, ids) in groups {
            let key = serde_json::json!(filter);
            let name = key.as_str().expect("filter names serialize as strings");
            for row in resources::list_resources(
                self.context.pool(),
                filter,
                None,
                ids.len() as i64,
                Some(&ids),
            )
            .await?
            {
                labels[name][row.id.to_string()] = json!(row.name);
            }
        }
        Ok(labels)
    }

    fn require_resource_view(actor: &Actor, filter: EventFilter) -> Result<(), ServiceError> {
        use Permission::*;
        let permission = match filter {
            EventFilter::InstanceId => InstancesView,
            EventFilter::VNodeId => VNodesView,
            EventFilter::UserId => UsersView,
            EventFilter::WorkspaceId => {
                actor.require(InstancesView)?;
                InstancesAssign
            }
            EventFilter::RoleId => RolesView,
            EventFilter::LocationId => LocationsView,
            EventFilter::BlueprintId => BlueprintsView,
            EventFilter::ThemeId => ThemesView,
            EventFilter::ExtensionId => ExtensionsView,
            EventFilter::PresetId => PanelConfigView,
            EventFilter::WebhookId => WebhooksView,
            EventFilter::Path | EventFilter::ApplicationId => {
                return Err(ServiceError::Validation("Choose a panel resource"));
            }
        };
        actor.require(permission)?;
        Ok(())
    }
}
