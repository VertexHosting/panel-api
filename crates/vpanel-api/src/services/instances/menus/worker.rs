use super::{
    Actor, DefaultMenus, InstanceScope, InstanceService, MenuImport, MenuReplacement, ServiceError,
    execution, is_valid_remote_id,
};
use crate::{
    db::instances::menu_imports::{self, MenuImportJob, PendingMenuImport},
    services::{
        access,
        sessions::{Principal, UserSession},
    },
};
use futures_util::{StreamExt, stream};
use serde::Deserialize;
use std::time::Duration;

#[derive(Deserialize)]
struct Installation {
    attempt: String,
    state: String,
    application_id: Option<String>,
}

impl InstanceService {
    pub(crate) async fn queue_menu_import(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        id: i64,
        attempt: &str,
        import: MenuImport,
    ) -> Result<(), ServiceError> {
        if !is_valid_remote_id(attempt) {
            return Err(ServiceError::Validation("Invalid installation attempt"));
        }
        let pending = PendingMenuImport {
            instance_id: id,
            attempt,
            actor_id: actor.principal.user_id(),
            session_id: actor
                .principal
                .session()
                .ok()
                .map(|session| session.session_id),
            panel_api_key_id: actor.principal.panel_key_id(),
            admin: scope == InstanceScope::Admin,
            revision: &import.replacement.revision,
            menus: serde_json::to_value(import.menus)
                .map_err(|_| ServiceError::Validation("Invalid menu definitions"))?,
        };
        menu_imports::enqueue_menu_import(self.context.pool(), pending).await?;
        Ok(())
    }

    pub async fn monitor_menu_imports(self) {
        let mut ticks = tokio::time::interval(Duration::from_secs(3));
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticks.tick().await;
            let jobs = match menu_imports::due_menu_imports(self.context.pool()).await {
                Ok(jobs) => jobs,
                Err(error) => {
                    tracing::warn!(%error, "Could not check pending menu imports");
                    continue;
                }
            };
            let service = &self;
            stream::iter(jobs).for_each_concurrent(4, |job| async move {
                if let Err(error) = service.poll_menu_import(&job).await {
                    tracing::warn!(%error, instance_id = job.instance_id, "Menu import deferred");
                }
            }).await;
        }
    }

    async fn poll_menu_import(&self, job: &MenuImportJob) -> Result<(), ServiceError> {
        let pool = self.context.pool();
        if job.expired {
            menu_imports::finish_menu_import(pool, job, "skipped").await?;
            return Ok(());
        }
        let node = self
            .vnodes
            .connect(&self.vnodes.credentials(job.vnode_id).await?)
            .await?;
        let path = format!("/instances/{}/provisioning", job.remote_id);
        let status: Installation = node.network_read(&path).await?;
        if status.attempt == job.attempt {
            match status.state.as_str() {
                "queued" | "running" => return Ok(()),
                "succeeded" => {
                    // Query vNode once for all named targets before taking any database locks.
                    let apps = if job.named_applications {
                        execution::application_ids(&node, &job.remote_id).await?
                    } else {
                        status.application_id.into_iter().collect()
                    };
                    match self.apply_menu_import(job, &apps).await {
                        Ok(()) => return Ok(()),
                        Err(ServiceError::Database(e)) => return Err(ServiceError::Database(e)),
                        Err(ServiceError::Access(access::AccessError::Database(e))) => {
                            return Err(ServiceError::Database(e));
                        }
                        Err(error) => {
                            tracing::warn!(%error, instance_id = job.instance_id, "Kept existing menus");
                        }
                    }
                }
                _ => {}
            }
        }
        // A failed, interrupted or superseded attempt cannot replace live menus.
        menu_imports::finish_menu_import(pool, job, "skipped").await?;
        Ok(())
    }

    async fn apply_menu_import(
        &self,
        job: &MenuImportJob,
        apps: &[String],
    ) -> Result<(), ServiceError> {
        let scope = if job.admin {
            InstanceScope::Admin
        } else {
            InstanceScope::Workspace
        };
        let principal = match (job.actor_id, job.session_id, job.panel_api_key_id) {
            (Some(user_id), Some(session_id), None) => Principal::User(UserSession {
                user_id,
                session_id,
            }),
            (None, None, Some(id)) if job.admin => Principal::PanelKey(id),
            _ => return Err(access::AccessError::Unauthorized.into()),
        };
        let (mut tx, actor) = self
            .context
            .access
            .begin_authorized_transaction(&principal)
            .await?;
        let Some((revision, value)) = menu_imports::lock_menu_import(&mut tx, job).await? else {
            return Ok(());
        };
        let menus: DefaultMenus = serde_json::from_value(value)
            .map_err(|_| ServiceError::Validation("Invalid pending menu definitions"))?;
        if !menus
            .targets()
            .application_ids(&job.remote_id)?
            .iter()
            .all(|id| apps.contains(id))
        {
            return Err(ServiceError::Conflict("The blueprint application changed"));
        }
        let import = MenuImport {
            menus,
            replacement: MenuReplacement {
                revision,
                confirmed: true,
            },
        };
        self.replace_menus(&mut tx, &actor, scope, job.instance_id, import, true)
            .await?;
        menu_imports::finish_menu_import(&mut *tx, job, "applied").await?;
        tx.commit().await?;
        Ok(())
    }
}
