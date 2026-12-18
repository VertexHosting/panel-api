use super::{
    Actor, DefaultMenus, Error, Instance, InstancesExec, InstancesReinstall, Scope, Transaction,
    VNodeService, authorize, db, execution, instances, manage_permission,
};
use crate::db::instances::menu_imports::{self, Preview};
use serde::Deserialize;

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Targets {
    pub instance: bool,
    pub application: bool,
}

impl Targets {
    fn authorize(self, actor: &Actor, scope: Scope, row: &Instance) -> Result<(), Error> {
        if !self.instance && !self.application {
            return Err(Error::Validation("This blueprint has no menus"));
        }
        if self.instance {
            authorize(actor, scope, row, manage_permission(false))?;
        }
        if self.application {
            authorize(actor, scope, row, manage_permission(true))?;
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Replacement {
    pub revision: String,
    #[serde(default)]
    pub confirmed: bool,
}

pub(crate) struct MenuImport {
    pub menus: DefaultMenus,
    pub replacement: Replacement,
}

impl MenuImport {
    // All menu writes use the same access lock. Recheck the approved revision
    // under that lock before dispatch and again when the installer succeeds.
    pub(crate) async fn check(
        &self,
        tx: &mut Transaction<'_>,
        actor: &Actor,
        scope: Scope,
        row: &Instance,
    ) -> Result<Preview, Error> {
        let target = self.menus.targets();
        target.authorize(actor, scope, row)?;
        if !db::lock_instance(tx, row.id).await? {
            return Err(Error::NotFound("Instance not found"));
        }
        let current =
            menu_imports::preview(&mut **tx, row, target.instance, target.application).await?;
        if self.menus.has_scripts() || current.has_scripts {
            authorize(actor, scope, row, InstancesExec)?;
        }
        if current.revision != self.replacement.revision {
            return Err(Error::Conflict(
                "Menus or assignment changed. Review the import again.",
            ));
        }
        if current.existing > 0 && !self.replacement.confirmed {
            return Err(Error::Conflict(
                "Confirm replacing the existing menus and scripts",
            ));
        }
        Ok(current)
    }
}

impl VNodeService {
    pub(crate) async fn check_menu_manager(
        &self,
        actor: &Actor,
        scope: Scope,
        id: i64,
    ) -> Result<(), Error> {
        let row = self.instance(actor, scope, id).await?;
        authorize(actor, scope, &row, manage_permission(false))
            .or_else(|_| authorize(actor, scope, &row, manage_permission(true)))
    }

    pub(crate) async fn menu_import_preview(
        &self,
        actor: &Actor,
        scope: Scope,
        id: i64,
        target: Targets,
    ) -> Result<Preview, Error> {
        let row = self.instance(actor, scope, id).await?;
        target.authorize(actor, scope, &row)?;
        Ok(menu_imports::preview(
            self.context.pool(),
            &row,
            target.instance,
            target.application,
        )
        .await?)
    }

    // An import without a reinstall must find the blueprint application first.
    // The user's choice of primary application is independent of that binding.
    pub(crate) async fn import_menus(
        &self,
        actor: &Actor,
        scope: Scope,
        id: i64,
        import: MenuImport,
    ) -> Result<Option<String>, Error> {
        let row = self.instance(actor, scope, id).await?;
        let targets = import.menus.targets();
        targets.authorize(actor, scope, &row)?;
        if targets.application {
            let node = self.connect(&self.credentials(row.vnode_id).await?).await?;
            execution::application_directory(&node, &row.remote_id, &row.remote_id).await?;
        }
        let (mut tx, current) = self.context.authorized(&actor.principal).await?;
        self.replace_menus(&mut tx, &current, scope, id, import, false)
            .await?;
        menu_imports::clear_skipped(&mut tx, id).await?;
        tx.commit().await?;
        Ok((!targets.instance).then_some(row.remote_id))
    }

    pub(super) async fn replace_menus(
        &self,
        tx: &mut Transaction<'_>,
        actor: &Actor,
        scope: Scope,
        id: i64,
        import: MenuImport,
        reinstall: bool,
    ) -> Result<(), Error> {
        let row = instances::get(&mut **tx, id, scope.viewer(actor)?)
            .await?
            .ok_or(Error::NotFound("Instance not found"))?;
        if reinstall {
            authorize(actor, scope, &row, InstancesReinstall)?;
        }
        let previous = import.check(tx, actor, scope, &row).await?;
        let target = import.menus.targets();
        if previous.existing > 0 {
            menu_imports::clear(tx, &row, target.instance, target.application).await?;
        }
        import
            .menus
            .insert(
                &self.context,
                tx,
                id,
                &row.remote_id,
                actor.principal.user_id,
            )
            .await
    }
}
