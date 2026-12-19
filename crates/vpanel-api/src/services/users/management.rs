use super::{Error, UserService};
use crate::{
    db::{
        audit,
        auth::{admin, users},
        workspaces,
    },
    permissions::Permission,
    services::{
        auth::{validation, verification::Purpose},
        sessions::Principal,
    },
};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Create {
    name: String,
    username: String,
    email: String,
    password: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Update {
    name: Option<String>,
    username: Option<String>,
    email: Option<String>,
}

#[derive(Serialize)]
pub struct MailResult {
    pub id: String,
    pub email_queued: Option<bool>,
}

impl UserService {
    pub async fn create(&self, principal: &Principal, input: Create) -> Result<MailResult, Error> {
        let name = validation::name(&input.name)?;
        let username = validation::username(&input.username)?;
        let email = validation::email(&input.email)?;
        let source = match *principal {
            Principal::User(session) => session.user_id.to_string(),
            Principal::PanelKey(id) => format!("panel-key-{id}"),
        };
        self.auth
            .limits
            .check("admin-create", &source, 30, 900)
            .await?;

        let (hash, purpose) = match input.password {
            Some(password) => {
                validation::new_password(&password)?;
                (
                    Some(self.auth.passwords.hash(password).await?),
                    Purpose::VerifyEmail,
                )
            }
            None => (None, Purpose::Setup),
        };

        let (mut tx, actor) = self
            .access
            .begin_admin_mutation(principal, Permission::UsersCreate)
            .await?;
        actor.require(Permission::UsersView)?;
        if matches!(principal, Principal::User(_)) {
            actor.ensure_can_create_user()?;
        }

        let id = self.ids.next()?;
        users::create(
            &mut tx,
            users::NewUser {
                id,
                username: &username,
                name: &name,
                email: &email,
                password_hash: hash.as_deref(),
                accepted_tos_version: None,
            },
        )
        .await?;
        let delivery = self
            .auth
            .issue_verification(&mut tx, id, &email, purpose)
            .await?;
        self.commit(tx, principal, id, "user.created").await?;
        Ok(MailResult {
            id: id.to_string(),
            email_queued: Some(self.auth.deliver_verification(delivery).await),
        })
    }

    pub async fn update(
        &self,
        principal: &Principal,
        id: i64,
        input: Update,
    ) -> Result<MailResult, Error> {
        let profile = input.name.is_some() || input.username.is_some();
        let permission = if input.email.is_some() {
            Permission::UsersChangeEmail
        } else if profile {
            Permission::UsersUpdateProfile
        } else {
            return Err(Error::Validation("Provide at least one profile field"));
        };
        let (mut tx, user) = self.target(principal, id, permission).await?;
        if profile {
            if input.email.is_some() {
                self.access
                    .actor_in(&mut tx, principal)
                    .await?
                    .require(Permission::UsersUpdateProfile)?;
            }
            let name = validation::name(input.name.as_deref().unwrap_or(&user.name))?;
            let username =
                validation::username(input.username.as_deref().unwrap_or(&user.username))?;
            users::update_profile(&mut tx, id, &username, &name).await?;
        }

        let email = input.email.as_deref().map(validation::email).transpose()?;
        let delivery = if let Some(email) = email.filter(|value| *value != user.email) {
            if user.acc_disabled_at.is_some() {
                return Err(Error::Forbidden(
                    "Enable this account before changing its email",
                ));
            }
            admin::change_email(&mut tx, id, &email).await?;
            Self::invalidate(&mut tx, id).await?;
            let purpose = if user.password_hash.is_some() {
                Purpose::VerifyEmail
            } else {
                Purpose::Setup
            };
            Some(
                self.auth
                    .issue_verification(&mut tx, id, &email, purpose)
                    .await?,
            )
        } else {
            None
        };
        let action = if delivery.is_some() {
            "user.email_changed"
        } else {
            "user.profile_updated"
        };
        self.commit(tx, principal, id, action).await?;
        let email_queued = match delivery {
            Some(delivery) => Some(self.auth.deliver_verification(delivery).await),
            None => None,
        };
        Ok(MailResult {
            id: id.to_string(),
            email_queued,
        })
    }

    pub async fn set_disabled(
        &self,
        principal: &Principal,
        id: i64,
        disabled: bool,
    ) -> Result<(), Error> {
        let (permission, action) = if disabled {
            (Permission::UsersDisable, "user.disabled")
        } else {
            (Permission::UsersEnable, "user.enabled")
        };
        let (mut tx, user) = self.target(principal, id, permission).await?;
        if user.acc_disabled_at.is_some() == disabled {
            return Ok(());
        }
        admin::set_disabled(&mut tx, id, disabled).await?;
        if disabled {
            Self::invalidate(&mut tx, id).await?;
        }
        self.commit(tx, principal, id, action).await
    }

    pub async fn delete(
        &self,
        principal: &Principal,
        id: i64,
        soft_delete: bool,
    ) -> Result<(), Error> {
        let (mut tx, _) = self.target(principal, id, Permission::UsersDelete).await?;
        if workspaces::owns(&mut tx, id).await? {
            return Err(Error::Forbidden(
                "Reassign or remove owned workspaces before deleting this account",
            ));
        }
        workspaces::clear_user(&mut tx, id).await?;
        admin::clear_roles(&mut tx, id).await?;
        Self::invalidate(&mut tx, id).await?;
        if soft_delete {
            users::soft_delete(&mut tx, id).await?;
        } else {
            users::hard_delete(&mut tx, id).await?;
        }

        // A hard-deleted user can no longer be the target of a foreign key.
        audit::record(
            &mut tx,
            audit::Event {
                id: self.ids.next()?,
                actor_id: Some(principal.session()?.user_id),
                target_user_id: soft_delete.then_some(id),
                role_id: None,
                action: "user.deleted",
                metadata: serde_json::json!({
                    "user_id": id.to_string(),
                    "soft_delete": soft_delete,
                }),
            },
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
}
