use super::{
    access::{self, AccessService, Actor, MemberAccess},
    auth::{AuthError, AuthService},
    ids::IdService,
};
use crate::{
    db::{
        self, Transaction, audit, sessions,
        users::{self, Account, DirectoryUser, User},
        verification_tokens, workspaces,
    },
    permissions::Permission,
    services::{
        auth::{validation, verification::VerificationPurpose},
        sessions::Principal,
    },
    webhooks::WebhookPublisher,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgPool;

#[derive(Serialize)]
pub struct UserDetails {
    #[serde(flatten)]
    account: Account,
    can_manage: bool,
    can_manage_roles: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateUserInput {
    name: String,
    username: String,
    email: String,
    password: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateUserInput {
    name: Option<String>,
    username: Option<String>,
    email: Option<String>,
    use_gravatar: Option<bool>,
}

#[derive(Serialize)]
pub struct UserMailResult {
    pub id: String,
    pub email_queued: Option<bool>,
}

#[derive(Clone)]
pub struct UserService {
    pool: PgPool,
    ids: IdService,
    access: AccessService,
    auth: AuthService,
    webhooks: WebhookPublisher,
}

impl UserService {
    pub fn new(
        pool: PgPool,
        ids: IdService,
        access: AccessService,
        auth: AuthService,
        webhooks: WebhookPublisher,
    ) -> Self {
        Self {
            pool,
            ids,
            access,
            auth,
            webhooks,
        }
    }

    pub async fn search_users(
        &self,
        query: &str,
        limit: i64,
        role_id: Option<i64>,
    ) -> Result<Vec<DirectoryUser>, AuthError> {
        Ok(users::search_users(&self.pool, query, limit, role_id).await?)
    }

    pub async fn list_users(
        &self,
        before: Option<i64>,
        limit: i64,
        query: &str,
    ) -> Result<Vec<Account>, AuthError> {
        let mut users = users::list_users(&self.pool, before, limit, query, None).await?;

        for u in users.iter_mut().filter(|u| u.use_gravatar) {
            let email = u.email.trim().to_lowercase();
            let hash = hex::encode(Sha256::digest(email.as_bytes()));

            u.profile_picture_url = Some(format!(
                "https://gravatar.com/avatar/{hash}?s=256&d=404&r=g"
            ));
        }

        Ok(users)
    }

    pub async fn get_user(&self, actor: &Actor, id: i64) -> Result<UserDetails, AuthError> {
        let account = users::list_users(&self.pool, None, 1, "", Some(id))
            .await?
            .pop()
            .ok_or(access::AccessError::NotFound("User not found"))?;
        let target =
            MemberAccess::from_roles(id, db::roles::list_user_roles(&self.pool, id).await?)?;
        let below = actor.ensure_below(target.highest_position).is_ok();
        Ok(UserDetails {
            can_manage: below
                && actor.ensure_grantable(&target.effective).is_ok()
                && actor
                    .ensure_instance_grantable(&target.granted_instances)
                    .is_ok(),
            can_manage_roles: account.acc_disabled_at.is_none()
                && (below || Some(id) == actor.principal.user_id()),
            account,
        })
    }

    pub async fn create_user(
        &self,
        principal: &Principal,
        input: CreateUserInput,
    ) -> Result<UserMailResult, AuthError> {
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
                    VerificationPurpose::VerifyEmail,
                )
            }
            None => (None, VerificationPurpose::Setup),
        };

        let (mut tx, actor) = self
            .access
            .begin_admin_transaction(principal, Permission::UsersCreate)
            .await?;
        actor.require(Permission::UsersView)?;
        if matches!(principal, Principal::User(_)) {
            actor.ensure_can_create_user()?;
        }

        let id = self.ids.next()?;
        users::create_user(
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
            .prepare_verification_email(&mut tx, id, &email, purpose, None)
            .await?;
        self.webhooks.user_created(&mut tx, id).await?;
        self.commit_user_change(tx, principal, id, "user.created")
            .await?;
        Ok(UserMailResult {
            id: id.to_string(),
            email_queued: Some(self.auth.queue_verification_email(delivery).await),
        })
    }

    pub async fn update_user(
        &self,
        principal: &Principal,
        id: i64,
        input: UpdateUserInput,
    ) -> Result<UserMailResult, AuthError> {
        let profile = input.name.is_some() || input.username.is_some();
        let permission = if input.email.is_some() {
            Permission::UsersChangeEmail
        } else if profile || input.use_gravatar.is_some() {
            Permission::UsersUpdateProfile
        } else {
            return Err(AuthError::Validation("Provide at least one profile field"));
        };
        let (mut tx, user) = self.begin_user_change(principal, id, permission).await?;
        if profile {
            if input.email.is_some() {
                self.access
                    .reload_actor(&mut tx, principal)
                    .await?
                    .require(Permission::UsersUpdateProfile)?;
            }
            let name = validation::name(input.name.as_deref().unwrap_or(&user.name))?;
            let username =
                validation::username(input.username.as_deref().unwrap_or(&user.username))?;
            users::update_profile(
                &mut tx,
                id,
                &username,
                &name,
                input.use_gravatar.unwrap_or(user.use_gravatar),
            )
            .await?;
        }

        let email = input.email.as_deref().map(validation::email).transpose()?;
        let delivery = if let Some(email) = email.filter(|value| *value != user.email) {
            if user.acc_disabled_at.is_some() {
                return Err(AuthError::Forbidden(
                    "Enable this account before changing its email",
                ));
            }
            users::change_email(&mut tx, id, &email).await?;
            Self::revoke_sessions_and_tokens(&mut tx, id).await?;
            let purpose = if user.password_hash.is_some() {
                VerificationPurpose::VerifyEmail
            } else {
                VerificationPurpose::Setup
            };
            Some(
                self.auth
                    .prepare_verification_email(&mut tx, id, &email, purpose, None)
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
        self.commit_user_change(tx, principal, id, action).await?;
        let email_queued = match delivery {
            Some(delivery) => Some(self.auth.queue_verification_email(delivery).await),
            None => None,
        };
        Ok(UserMailResult {
            id: id.to_string(),
            email_queued,
        })
    }

    pub async fn set_user_disabled(
        &self,
        principal: &Principal,
        id: i64,
        disabled: bool,
    ) -> Result<(), AuthError> {
        let (permission, action) = if disabled {
            (Permission::UsersDisable, "user.disabled")
        } else {
            (Permission::UsersEnable, "user.enabled")
        };
        let (mut tx, user) = self.begin_user_change(principal, id, permission).await?;
        if user.acc_disabled_at.is_some() == disabled {
            return Ok(());
        }
        users::set_user_disabled(&mut tx, id, disabled).await?;
        if disabled {
            Self::revoke_sessions_and_tokens(&mut tx, id).await?;
        }
        self.commit_user_change(tx, principal, id, action).await
    }

    pub async fn delete_user(
        &self,
        principal: &Principal,
        id: i64,
        soft_delete: bool,
    ) -> Result<(), AuthError> {
        let (mut tx, _) = self
            .begin_user_change(principal, id, Permission::UsersDelete)
            .await?;
        if workspaces::owns_workspaces(&mut tx, id).await? {
            return Err(AuthError::Forbidden(
                "Reassign or remove owned workspaces before deleting this account",
            ));
        }
        workspaces::clear_workspace_user(&mut tx, id).await?;
        users::clear_user_roles(&mut tx, id).await?;
        Self::revoke_sessions_and_tokens(&mut tx, id).await?;
        if soft_delete {
            users::soft_delete_user(&mut tx, id).await?;
        } else {
            users::hard_delete_user(&mut tx, id).await?;
        }

        // A hard-deleted user can no longer be the target of a foreign key.
        crate::services::audit::AuditService::record_audit_event(
            &self.ids,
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

    pub async fn send_user_account_link(
        &self,
        principal: &Principal,
        id: i64,
    ) -> Result<UserMailResult, AuthError> {
        self.auth
            .limits
            .check(
                "admin-send-link",
                &format!("{}:{id}", principal.session()?.user_id),
                3,
                900,
            )
            .await?;
        let (mut tx, user) = self
            .begin_user_change(principal, id, Permission::UsersSendReset)
            .await?;
        if user.acc_disabled_at.is_some() {
            return Err(AuthError::Forbidden(
                "Enable this account before sending a link",
            ));
        }
        let purpose = if user.password_hash.is_none() {
            VerificationPurpose::Setup
        } else if user.email_verified_at.is_none() {
            VerificationPurpose::VerifyEmail
        } else {
            VerificationPurpose::ResetPassword
        };

        let delivery = self
            .auth
            .prepare_verification_email(&mut tx, id, &user.email, purpose, None)
            .await?;
        self.commit_user_change(tx, principal, id, "user.link_requested")
            .await?;
        Ok(UserMailResult {
            id: id.to_string(),
            email_queued: Some(self.auth.queue_verification_email(delivery).await),
        })
    }

    pub async fn list_user_sessions(
        &self,
        principal: &Principal,
        id: i64,
    ) -> Result<Vec<sessions::Session>, AuthError> {
        let (mut tx, _) = self
            .begin_user_change(principal, id, Permission::SessionsViewAny)
            .await?;
        let sessions = sessions::list_sessions(&mut *tx, id).await?;
        tx.commit().await?;
        Ok(sessions)
    }

    pub async fn revoke_user_session(
        &self,
        principal: &Principal,
        id: i64,
        session: Option<i64>,
    ) -> Result<(), AuthError> {
        let (mut tx, _) = self
            .begin_user_change(principal, id, Permission::SessionsRevokeAny)
            .await?;
        let action = match session {
            Some(session) => {
                if !sessions::delete_session(&mut *tx, id, session).await? {
                    return Err(AuthError::SessionNotFound);
                }
                "user.session_revoked"
            }
            None => {
                sessions::revoke_logins(&mut tx, id).await?;
                "user.sessions_revoked"
            }
        };
        self.commit_user_change(tx, principal, id, action).await
    }

    // Acquire the same lock as role mutations before checking the live hierarchy.
    async fn begin_user_change(
        &self,
        principal: &Principal,
        id: i64,
        permission: Permission,
    ) -> Result<(Transaction<'_>, User), AuthError> {
        let (mut tx, actor) = self
            .access
            .begin_admin_transaction(principal, permission)
            .await?;
        actor.require(Permission::UsersView)?;
        let user = users::lock_user(&mut tx, id)
            .await?
            .filter(|user| user.deleted_at.is_none())
            .ok_or(access::AccessError::NotFound("User not found"))?;
        let target = MemberAccess::from_roles(id, db::roles::list_user_roles(&mut *tx, id).await?)?;
        actor.ensure_below(target.highest_position)?;
        actor.ensure_grantable(&target.effective)?;
        actor.ensure_instance_grantable(&target.granted_instances)?;
        Ok((tx, user))
    }

    async fn commit_user_change(
        &self,
        mut tx: Transaction<'_>,
        principal: &Principal,
        id: i64,
        action: &'static str,
    ) -> Result<(), AuthError> {
        crate::services::audit::AuditService::record_audit_event(
            &self.ids,
            &mut tx,
            audit::Event {
                id: self.ids.next()?,
                actor_id: principal.user_id(),
                target_user_id: Some(id),
                role_id: None,
                action,
                metadata: match principal.panel_key_id() {
                    Some(key_id) => serde_json::json!({"panel_api_key_id":key_id.to_string()}),
                    None => serde_json::json!({}),
                },
            },
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn revoke_sessions_and_tokens(
        tx: &mut Transaction<'_>,
        id: i64,
    ) -> Result<(), AuthError> {
        sessions::delete_all_sessions(tx, id).await?;
        verification_tokens::delete_user_verification_tokens(tx, id).await?;
        Ok(())
    }
}
