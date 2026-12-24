use crate::webhooks::events::Event;
use crate::{
    db::{panel_config::Appearance, sessions, themes, users, verification_tokens},
    security::passwords::PasswordService,
    services::{
        auth::{AuthError, validation},
        rate_limits::RateLimitService,
        sessions::Principal,
    },
};
use sha2::{Digest, Sha256};
use sqlx::PgPool;

pub use users::User;

#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppearancePreference {
    Appearance(Option<Appearance>),
    ThemeId(String),
}

pub struct UpdateProfileInput {
    pub username: Option<String>,
    pub name: Option<String>,
    pub use_gravatar: Option<bool>,
}

#[derive(Clone)]
pub struct ProfileService {
    pool: PgPool,
    webhooks: crate::webhooks::WebhookPublisher,
    passwords: PasswordService,
    limits: RateLimitService,
}

impl ProfileService {
    pub fn new(
        pool: PgPool,
        passwords: PasswordService,
        limits: RateLimitService,
        webhooks: crate::webhooks::WebhookPublisher,
    ) -> Self {
        Self {
            pool,
            webhooks,
            passwords,
            limits,
        }
    }

    pub async fn get_profile(&self, principal: &Principal) -> Result<User, AuthError> {
        let user = users::get_user(&self.pool, principal.session()?.user_id)
            .await?
            .ok_or(AuthError::Unauthorized)?;

        user.ensure_account_available()?;
        Ok(Self::with_profile_picture(user))
    }

    pub async fn update_appearance(
        &self,
        principal: &Principal,
        preference: AppearancePreference,
    ) -> Result<User, AuthError> {
        let user_id = principal.session()?.user_id;
        let mut transaction = self.pool.begin().await?;
        let (appearance, theme_id) = match preference {
            AppearancePreference::Appearance(layout) => (layout, None),
            AppearancePreference::ThemeId(value) => {
                let id = value
                    .parse::<i64>()
                    .ok()
                    .filter(|id| *id > 0)
                    .ok_or(AuthError::Validation("Invalid theme ID"))?;
                let layout = themes::lock_selectable_theme(&mut transaction, id)
                    .await?
                    .ok_or(AuthError::Validation("This theme is no longer available"))?;
                (Some(layout), Some(id))
            }
        };
        let user = users::update_appearance(&mut transaction, user_id, appearance, theme_id)
            .await?
            .ok_or(AuthError::Unauthorized)?;
        self.webhooks
            .user_event(&mut transaction, Event::UserProfileUpdated, user_id)
            .await?;
        transaction.commit().await?;
        Ok(Self::with_profile_picture(user))
    }

    pub async fn update_profile(
        &self,
        principal: &Principal,
        input: UpdateProfileInput,
    ) -> Result<User, AuthError> {
        let username = input
            .username
            .as_deref()
            .map(validation::username)
            .transpose()?;
        let name = input.name.as_deref().map(validation::name).transpose()?;

        if username.is_none() && name.is_none() && input.use_gravatar.is_none() {
            return Err(AuthError::Validation(
                "Provide a username or name to update",
            ));
        }

        let mut transaction = self.pool.begin().await?;
        let current = users::lock_user(&mut transaction, principal.session()?.user_id)
            .await?
            .ok_or(AuthError::Unauthorized)?;
        current.ensure_account_available()?;

        let user = users::update_profile(
            &mut transaction,
            current.id,
            username.as_deref().unwrap_or(&current.username),
            name.as_deref().unwrap_or(&current.name),
            input.use_gravatar.unwrap_or(current.use_gravatar),
        )
        .await?;

        self.webhooks
            .user_event(&mut transaction, Event::UserProfileUpdated, current.id)
            .await?;
        transaction.commit().await?;

        Ok(Self::with_profile_picture(user))
    }

    pub async fn change_password(
        &self,
        principal: &Principal,
        current_password: String,
        new_password: String,
    ) -> Result<(), AuthError> {
        validation::existing_password(&current_password)?;
        validation::new_password(&new_password)?;

        let verified_hash = self.verify_password(principal, current_password).await?;
        let new_hash = self.passwords.hash(new_password).await?;

        let mut transaction = self.pool.begin().await?;
        let current = users::lock_user(&mut transaction, principal.session()?.user_id)
            .await?
            .ok_or(AuthError::Unauthorized)?;
        current.ensure_account_available()?;

        if current.password_hash != verified_hash {
            return Err(AuthError::InvalidCredentials);
        }

        users::set_password(&mut transaction, current.id, &new_hash).await?;
        sessions::delete_all_sessions(&mut transaction, current.id).await?;
        verification_tokens::delete_user_verification_tokens(&mut transaction, current.id).await?;

        self.webhooks
            .user_event(&mut transaction, Event::UserPasswordChanged, current.id)
            .await?;
        transaction.commit().await?;

        Ok(())
    }

    pub async fn delete_profile(
        &self,
        principal: &Principal,
        password: String,
    ) -> Result<(), AuthError> {
        validation::existing_password(&password)?;
        let verified_hash = self.verify_password(principal, password).await?;

        let mut transaction = self.pool.begin().await?;
        crate::db::roles::access::lock_access(&mut transaction).await?;
        let current = users::lock_user(&mut transaction, principal.session()?.user_id)
            .await?
            .ok_or(AuthError::Unauthorized)?;
        current.ensure_account_available()?;

        if current.password_hash != verified_hash {
            return Err(AuthError::InvalidCredentials);
        }

        if crate::db::roles::access::is_owner(&mut transaction, current.id).await? {
            return Err(AuthError::Forbidden(
                "Transfer ownership with the local CLI before deleting an Owner account",
            ));
        }

        if crate::db::workspaces::owns_workspaces(&mut transaction, current.id).await? {
            return Err(AuthError::Forbidden(
                "Remove your owned workspaces before deleting your account",
            ));
        }
        crate::db::workspaces::clear_workspace_user(&mut transaction, current.id).await?;
        users::soft_delete_user(&mut transaction, current.id).await?;
        sessions::delete_all_sessions(&mut transaction, current.id).await?;
        verification_tokens::delete_user_verification_tokens(&mut transaction, current.id).await?;

        self.webhooks
            .user_event(&mut transaction, Event::UserDeleted, current.id)
            .await?;
        transaction.commit().await?;

        Ok(())
    }

    pub(crate) async fn verify_password(
        &self,
        principal: &Principal,
        password: String,
    ) -> Result<Option<String>, AuthError> {
        self.limits
            .check(
                "sensitive-operation",
                &principal.session()?.user_id.to_string(),
                10,
                900,
            )
            .await?;

        let user = self.get_profile(principal).await?;
        let stored_hash = user.password_hash;
        let valid = self.passwords.verify(password, stored_hash.clone()).await?;

        if !valid {
            return Err(AuthError::InvalidCredentials);
        }

        Ok(stored_hash)
    }

    fn with_profile_picture(mut user: User) -> User {
        if user.use_gravatar {
            let email = user.email.trim().to_lowercase();
            let hash = hex::encode(Sha256::digest(email.as_bytes()));

            user.profile_picture_url = Some(format!(
                "https://gravatar.com/avatar/{hash}?s=256&d=404&r=g"
            ));
        }

        user
    }
}
