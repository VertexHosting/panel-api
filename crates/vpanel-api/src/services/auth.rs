use crate::webhooks::events::Event;
mod error;
pub mod validation;
pub mod verification;

pub use self::error::AuthError;
use crate::db::panel_settings;
use crate::{
    db::{sessions, users},
    integrations::mail::MailService,
    security::{passwords::PasswordService, tokens::Token},
    services::{ids::IdService, rate_limits::RateLimitService},
    webhooks::WebhookPublisher,
};
use chrono::{DateTime, Utc};
use sqlx::PgPool;
use verification::VerificationPurpose;

pub struct LoginInput {
    pub email: String,
    pub password: String,
    pub ip: String,
    pub user_agent: Option<String>,
}

pub struct LoginResult {
    pub token: String,
    pub session_id: i64,
    pub expires_at: DateTime<Utc>,
}

pub struct RegisterInput {
    pub username: String,
    pub name: String,
    pub email: String,
    pub password: String,
    pub accepted_tos_version: Option<String>,
}

#[derive(Clone)]
pub struct AuthService {
    pool: PgPool,
    ids: IdService,
    pub(super) passwords: PasswordService,
    mail: MailService,
    pub(super) limits: RateLimitService,
    webhooks: WebhookPublisher,
}

impl AuthService {
    pub fn new(
        pool: PgPool,
        ids: IdService,
        passwords: PasswordService,
        mail: MailService,
        limits: RateLimitService,
        webhooks: WebhookPublisher,
    ) -> Self {
        Self {
            pool,
            ids,
            passwords,
            mail,
            limits,
            webhooks,
        }
    }

    pub async fn login(&self, input: LoginInput) -> Result<LoginResult, AuthError> {
        // 1. Verify credentials using the same expensive path for unknown accounts.
        let email = validation::email(&input.email)?;
        validation::existing_password(&input.password)?;

        self.limits.check("login-email", &email, 10, 900).await?;

        let user = users::get_user_by_email(&self.pool, &email).await?;
        let stored_hash = user.as_ref().and_then(|user| user.password_hash.clone());
        let valid = self
            .passwords
            .verify(input.password, stored_hash.clone())
            .await?;

        if !valid {
            return Err(AuthError::InvalidCredentials);
        }

        let user = user.ok_or(AuthError::InvalidCredentials)?;

        // 2. Lock the account to serialize login against password resets and deletion.
        let mut transaction = self.pool.begin().await?;
        let current = users::lock_user(&mut transaction, user.id)
            .await?
            .ok_or(AuthError::InvalidCredentials)?;

        if current.ensure_account_available().is_err()
            || current.password_hash != stored_hash
            || current.email != email
        {
            return Err(AuthError::InvalidCredentials);
        }

        if current.email_verified_at.is_none() {
            return Err(AuthError::EmailUnverified);
        }

        // 3. Pause IP checks only when an administrator has turned email off.
        if panel_settings::mail_enabled(&mut *transaction).await?
            && !sessions::touch_recognized_ip(&mut transaction, current.id, &input.ip).await?
        {
            let delivery = self
                .prepare_verification_email(
                    &mut transaction,
                    current.id,
                    &current.email,
                    VerificationPurpose::VerifyIp,
                    Some(&input.ip),
                )
                .await?;
            self.webhooks
                .user_event(
                    &mut transaction,
                    Event::UserLoginVerificationRequested,
                    current.id,
                )
                .await?;
            transaction.commit().await?;

            if !self.queue_verification_email(delivery).await {
                return Err(AuthError::MailUnavailable);
            }
            return Err(AuthError::UnrecognizedIp);
        }

        // 4. Persist only the token hash; the raw bearer token leaves here once.
        sessions::prune_sessions(&mut transaction, current.id).await?;

        let token = Token::session()?;
        let session = sessions::create_session(
            &mut transaction,
            sessions::NewSession {
                id: self.ids.next()?,
                user_id: current.id,
                hash: &token.hash,
                ip: Some(&input.ip),
                user_agent: input.user_agent.as_deref(),
            },
        )
        .await?;

        self.webhooks
            .user_event(&mut transaction, Event::UserLoggedIn, current.id)
            .await?;
        transaction.commit().await?;

        Ok(LoginResult {
            token: token.raw,
            session_id: session.id,
            expires_at: session.expires_at,
        })
    }

    pub async fn register(&self, input: RegisterInput) -> Result<(), AuthError> {
        if !crate::db::panel_config::get_panel_config(&self.pool)
            .await?
            .registration_enabled
        {
            return Err(AuthError::Forbidden("Registration is closed"));
        }

        Self::require_mail(&self.pool).await?;

        // 1. Normalize and validate before doing expensive password work.
        let username = validation::username(&input.username)?;
        let name = validation::name(&input.name)?;
        let email = validation::email(&input.email)?;
        let accepted_tos_version = validation::tos_version(input.accepted_tos_version)?;

        validation::new_password(&input.password)?;

        // 2. Hash even duplicate registrations to avoid a fast account-existence path.
        let password_hash = self.passwords.hash(input.password).await?;

        if users::get_user_by_email(&self.pool, &email)
            .await?
            .is_some()
        {
            return Ok(());
        }

        // 3. Commit account creation and the verification token together.
        let user_id = self.ids.next()?;
        let mut transaction = self.pool.begin().await?;

        if !crate::db::panel_config::allow_registration(&mut transaction).await? {
            return Err(AuthError::Forbidden("Registration is closed"));
        }

        let result = users::create_user(
            &mut transaction,
            users::NewUser {
                id: user_id,
                username: &username,
                name: &name,
                email: &email,
                password_hash: Some(&password_hash),
                accepted_tos_version: accepted_tos_version.as_deref(),
            },
        )
        .await;

        if let Err(error) = result {
            transaction.rollback().await?;

            // Concurrent registrations with this email get the same generic response.
            if users::get_user_by_email(&self.pool, &email)
                .await?
                .is_some()
            {
                return Ok(());
            }

            return Err(error.into());
        }

        let delivery = self
            .prepare_verification_email(
                &mut transaction,
                user_id,
                &email,
                VerificationPurpose::VerifyEmail,
                None,
            )
            .await?;
        self.webhooks
            .user_created(&mut transaction, user_id)
            .await?;
        transaction.commit().await?;

        // Tokens remain valid if delivery fails; the user can request a resend.
        self.queue_verification_email(delivery).await;

        Ok(())
    }
}

impl users::User {
    pub(super) fn ensure_account_available(&self) -> Result<(), AuthError> {
        if self.deleted_at.is_some() || self.acc_disabled_at.is_some() {
            return Err(AuthError::AccountUnavailable);
        }

        Ok(())
    }
}
