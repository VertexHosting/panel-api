use super::{
    Actor, DefaultMenus, Instance, InstanceScope, InstanceService, InstancesExec,
    InstancesReinstall, ServiceError, Transaction, db, execution, instances, manage_permission,
};
use crate::db::instances::menu_imports::{self, MenuImportPreview};
use serde::{Deserialize, Deserializer};
use std::collections::BTreeSet;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MenuImportTargets {
    pub instance: bool,
    pub application: bool,
    #[serde(
        default,
        deserialize_with = "MenuImportTargets::parse_application_keys"
    )]
    pub application_keys: BTreeSet<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MenuReplacement {
    pub revision: String,
    #[serde(default)]
    pub confirmed: bool,
}

pub(crate) struct MenuImport {
    pub menus: DefaultMenus,
    pub replacement: MenuReplacement,
}

impl MenuImportTargets {
    pub(super) fn application_ids(&self, remote: &str) -> Result<Vec<String>, ServiceError> {
        if self.application_keys.is_empty() {
            // Existing clients request the single reserved application with a boolean.
            return Ok(if self.application {
                vec![remote.to_owned()]
            } else {
                Vec::new()
            });
        }
        if !self.application || self.application_keys.len() > vertex_blueprint::MAX_APPLICATIONS {
            return Err(ServiceError::Validation("Invalid menu application targets"));
        }
        let mut ids = Vec::new();
        for key in &self.application_keys {
            if !vertex_blueprint::valid_application_key(key) {
                return Err(ServiceError::Validation("Invalid menu application keys"));
            }
            ids.push(vertex_blueprint::application_id(remote, key));
        }
        Ok(ids)
    }

    fn parse_application_keys<'de, D: Deserializer<'de>>(
        input: D,
    ) -> Result<BTreeSet<String>, D::Error> {
        let keys = String::deserialize(input)?;
        Ok(keys.split(',').map(str::to_owned).collect())
    }

    fn authorize(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        row: &Instance,
    ) -> Result<(), ServiceError> {
        if !self.instance && !self.application {
            return Err(ServiceError::Validation("This blueprint has no menus"));
        }
        if self.instance {
            scope.require_instance_permission(actor, row, manage_permission(false))?;
        }
        if self.application {
            scope.require_instance_permission(actor, row, manage_permission(true))?;
        }
        Ok(())
    }
}

impl MenuImport {
    // All menu writes use the same access lock. Recheck the approved revision
    // under that lock before dispatch and again when the installer succeeds.
    pub(crate) async fn check(
        &self,
        tx: &mut Transaction<'_>,
        actor: &Actor,
        scope: InstanceScope,
        row: &Instance,
    ) -> Result<MenuImportPreview, ServiceError> {
        let target = self.menus.targets();
        target.authorize(actor, scope, row)?;
        if !db::lock_instance(tx, row.id).await? {
            return Err(ServiceError::NotFound("Instance not found"));
        }
        let current = menu_imports::preview_menu_import(
            &mut **tx,
            row,
            target.instance,
            &target.application_ids(&row.remote_id)?,
        )
        .await?;
        if self.menus.has_scripts() || current.has_scripts {
            scope.require_instance_permission(actor, row, InstancesExec)?;
        }
        if current.revision != self.replacement.revision {
            return Err(ServiceError::Conflict(
                "Menus or assignment changed. Review the import again.",
            ));
        }
        if current.existing > 0 && !self.replacement.confirmed {
            return Err(ServiceError::Conflict(
                "Confirm replacing the existing menus and scripts",
            ));
        }
        Ok(current)
    }
}

impl InstanceService {
    pub(crate) async fn check_menu_manager(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        id: i64,
    ) -> Result<(), ServiceError> {
        let row = self.get_instance(actor, scope, id).await?;
        if scope
            .require_instance_permission(actor, &row, manage_permission(false))
            .is_ok()
        {
            return Ok(());
        }
        scope.require_instance_permission(actor, &row, manage_permission(true))
    }

    pub(crate) async fn preview_menu_import(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        id: i64,
        target: MenuImportTargets,
    ) -> Result<MenuImportPreview, ServiceError> {
        let row = self.get_instance(actor, scope, id).await?;
        target.authorize(actor, scope, &row)?;
        Ok(menu_imports::preview_menu_import(
            self.context.pool(),
            &row,
            target.instance,
            &target.application_ids(&row.remote_id)?,
        )
        .await?)
    }

    // An import without a reinstall must find the blueprint application first.
    // The user's choice of primary application is independent of that binding.
    pub(crate) async fn import_menus(
        &self,
        actor: &Actor,
        scope: InstanceScope,
        id: i64,
        import: MenuImport,
    ) -> Result<Option<String>, ServiceError> {
        let row = self.get_instance(actor, scope, id).await?;
        let targets = import.menus.targets();
        targets.authorize(actor, scope, &row)?;
        let ids = targets.application_ids(&row.remote_id)?;
        if targets.application {
            let node = self
                .vnodes
                .connect(&self.vnodes.credentials(row.vnode_id).await?)
                .await?;
            let available = execution::application_ids(&node, &row.remote_id).await?;
            if !ids.iter().all(|id| available.contains(id)) {
                return Err(ServiceError::NotFound(
                    "A blueprint application is missing on this instance",
                ));
            }
        }
        let (mut tx, current) = self
            .context
            .access
            .begin_authorized_transaction(&actor.principal)
            .await?;
        self.replace_menus(&mut tx, &current, scope, id, import, false)
            .await?;
        menu_imports::clear_skipped(&mut tx, id).await?;
        tx.commit().await?;
        Ok(if targets.instance {
            None
        } else {
            ids.into_iter().next()
        })
    }

    pub(super) async fn replace_menus(
        &self,
        tx: &mut Transaction<'_>,
        actor: &Actor,
        scope: InstanceScope,
        id: i64,
        import: MenuImport,
        reinstall: bool,
    ) -> Result<(), ServiceError> {
        let row = instances::get_instance(&mut **tx, id, scope.viewer(actor)?)
            .await?
            .ok_or(ServiceError::NotFound("Instance not found"))?;
        if reinstall {
            scope.require_instance_permission(actor, &row, InstancesReinstall)?;
        }
        let previous = import.check(tx, actor, scope, &row).await?;
        let target = import.menus.targets();
        if previous.existing > 0 {
            menu_imports::clear_menu_import(
                tx,
                &row,
                target.instance,
                &target.application_ids(&row.remote_id)?,
            )
            .await?;
        }
        import
            .menus
            .insert(&self.context, tx, id, &row.remote_id, actor.principal)
            .await
    }
}
