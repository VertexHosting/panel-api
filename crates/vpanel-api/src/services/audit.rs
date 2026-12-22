use super::access::{AccessError, Actor};
use crate::{
    db::audit::{self, Profile},
    permissions::Permission,
};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::PgPool;

#[derive(Serialize)]
pub struct AuditRecord {
    id: String,
    actor_id: Option<String>,
    target_user_id: Option<String>,
    role_id: Option<String>,
    actor: Option<Profile>,
    target_user: Option<Profile>,
    role_name: Option<String>,
    panel_key_name: Option<String>,
    instance_name: Option<String>,
    vnode_label: Option<String>,
    action: String,
    metadata: Value,
    created_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct AuditPage {
    events: Vec<AuditRecord>,
    next_cursor: Option<String>,
}

pub struct AuditService {
    pool: PgPool,
}

impl AuditService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn list_audit_events(
        &self,
        actor: &Actor,
        before: Option<i64>,
        limit: i64,
    ) -> Result<AuditPage, AccessError> {
        let mut events = audit::list_audit_events(&self.pool, before, limit + 1).await?;
        let more = events.len() as i64 > limit;
        let mut output = Vec::new();
        // The audit permission covers historical records. Live directory and
        // instance lookups still require the corresponding read permissions.
        let may = |permission| actor.access.effective.contains(permission);
        let viewer = actor.principal.user_id().map(|id| id.to_string());
        let visible = |profile: &Profile| {
            may(Permission::UsersView) || viewer.as_ref() == Some(&profile.user_id)
        };

        for rec in &mut events {
            if let Some(actor) = &mut rec.actor
                && actor.use_gravatar
            {
                let email = actor.email.trim().to_lowercase();
                let hash = hex::encode(Sha256::digest(email.as_bytes()));

                actor.profile_picture_url = Some(format!(
                    "https://gravatar.com/avatar/{hash}?s=256&d=404&r=g"
                ));
            }
        }

        for event in events.into_iter().take(limit as usize) {
            output.push(AuditRecord {
                id: event.id.to_string(),
                actor_id: event.actor_id.map(|id| id.to_string()),
                target_user_id: event.target_user_id.map(|id| id.to_string()),
                role_id: event.role_id.map(|id| id.to_string()),
                actor: event.actor.map(|p| p.0).filter(visible),
                target_user: event.target_user.map(|p| p.0).filter(visible),
                role_name: event.role_name.filter(|_| may(Permission::RolesView)),
                panel_key_name: event
                    .panel_key_name
                    .filter(|_| may(Permission::PanelApiKeysView)),
                instance_name: event
                    .instance_name
                    .filter(|_| may(Permission::InstancesView)),
                vnode_label: event.vnode_label.filter(|_| may(Permission::VNodesView)),
                action: event.action,
                metadata: event.metadata,
                created_at: event.created_at,
            });
        }

        let next_cursor = if more {
            output.last().map(|event| event.id.clone())
        } else {
            None
        };

        Ok(AuditPage {
            events: output,
            next_cursor,
        })
    }
}
