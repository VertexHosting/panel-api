use super::{PublishError, WebhookPublisher, events::Event};
use crate::db::{Transaction, audit};
use serde_json::json;

impl WebhookPublisher {
    // Share the mutation's transaction, never the full audit metadata. It can contain
    // endpoints, user details, credentials and other private configuration.
    pub async fn publish_audit(
        &self,
        tx: &mut Transaction<'_>,
        record: &audit::Event,
    ) -> Result<(), PublishError> {
        let Some(event) = Event::from_audit(record.action) else {
            return Ok(());
        };
        let metadata = &record.metadata;
        let details = &metadata["details"];
        let mut data = json!({});
        if let (Some(resource), Some(id)) = (
            metadata["resource"].as_str(),
            metadata["resource_id"].as_str(),
        ) {
            let key = match resource {
                "vnode_location" => "location_id".to_owned(),
                "panel_config" => "preset_id".to_owned(),
                _ => format!("{resource}_id"),
            };
            data[key] = json!(id);
        }
        if let Some(id) = record.target_user_id {
            data["user_id"] = json!(id.to_string());
        }
        if let Some(id) = record.role_id {
            data["role_id"] = json!(id.to_string());
        }
        for field in ["key_id", "user_id"] {
            if let Some(id) = metadata[field].as_str() {
                data[field] = json!(id);
            }
        }
        for field in [
            "instance_id",
            "vnode_id",
            "workspace_id",
            "user_id",
            "location_id",
            "menu_id",
            "item_id",
            "application_id",
            "subscription_id",
            "operation",
            "operation_id",
        ] {
            if let Some(value) = details[field].as_str() {
                data[field] = json!(value);
            }
        }
        if matches!(
            event,
            Event::WorkspaceJoined | Event::WorkspaceDeclined | Event::WorkspaceLeft
        ) && let Some(id) = record.actor_id
        {
            data["user_id"] = json!(id.to_string());
        }
        if event == Event::InstanceAssignmentChanged {
            data["user_id"] = details["owner"].clone();
            data["workspace_id"] = details["workspace"].clone();
        }
        self.publish(tx, event, data).await
    }
}
