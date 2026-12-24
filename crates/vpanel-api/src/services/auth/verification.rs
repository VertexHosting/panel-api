use super::{AuthError, AuthService, validation};
use crate::webhooks::events::Event;
use crate::{
    db::{Transaction, sessions, users, verification_tokens},
    integrations::mail::{ActionTemplate, Email},
    security::tokens::{self, Token},
    services::sessions::Principal,
};
use zeroize::Zeroizing;

#[derive(Clone, Copy)]
pub enum VerificationPurpose {
    VerifyEmail,
    Setup,
    ResetPassword,
    ChangeEmail,
    VerifyIp,
}

impl VerificationPurpose {
    pub fn as_str(self) -> &'static str {
        match self {
            // Setup verifies the email of an account with no password. A resend
            // replaces the same verification slot, never a password reset.
            Self::VerifyEmail | Self::Setup => "verify_email",
            Self::ResetPassword => "reset_password",
            Self::ChangeEmail => "change_email",
            Self::VerifyIp => "verify_ip",
        }
    }

    fn lifetime_seconds(self) -> i32 {
        match self {
            Self::VerifyEmail | Self::Setup => 24 * 60 * 60,
            Self::ResetPassword => 30 * 60,
            Self::ChangeEmail => 60 * 60,
            Self::VerifyIp => 60 * 60,
        }
    }

    fn template(self, panel: &str, login_ip: Option<&str>) -> ActionTemplate {
        match self {
            Self::VerifyEmail => ActionTemplate {
                path: "auth/verify-email",
                subject: format!("Verify your email for {panel}"),
                heading: "Verify your email.",
                body: "Confirm your email address to finish creating your account.".into(),
                button: "Verify email",
                notice: "If you didn’t create an account, you can ignore this email.",
            },
            Self::Setup => ActionTemplate {
                path: "auth/setup",
                subject: format!("Set up your {panel} account"),
                heading: "Welcome aboard.",
                body: "An administrator created an account for you. Confirm your email and choose a password to get started.".into(),
                button: "Set up account",
                notice: "If you weren’t expecting an invitation, you can ignore this email.",
            },
            Self::ResetPassword => ActionTemplate {
                path: "auth/reset-password",
                subject: format!("Reset your {panel} password"),
                heading: "Reset your password.",
                body: "We received a request to reset your password. Choose a new one to get back into your account.".into(),
                button: "Reset password",
                notice: "If you didn’t request a reset, you can ignore this email. Your password won’t change.",
            },
            Self::ChangeEmail => ActionTemplate {
                path: "auth/verify-email-change",
                subject: format!("Confirm your new email for {panel}"),
                heading: "Confirm your new email.",
                body: "Once you confirm this address, you’ll use it to sign in to your account.".into(),
                button: "Confirm email",
                notice: "If you didn’t request this change, don’t confirm the address.",
            },
            Self::VerifyIp => {
                let ip = login_ip.unwrap_or("an unrecognized IP address");
                ActionTemplate {
                    path: "auth/recognize-ip",
                    subject: format!("Review your {panel} login attempt from an unrecognized IP"),
                    heading: "Was this you?",
                    body: format!("Someone entered your correct password from {ip}. Only approve this address if you tried to sign in."),
                    button: "Review sign-in",
                    notice: "If this wasn’t you, don’t approve the address. Change your password right away.",
                }
            }
        }
    }
}

impl AuthService {
    pub async fn resend_verification_email(&self, email: String) -> Result<(), AuthError> {
        self.request_verification(email, VerificationPurpose::VerifyEmail)
            .await
    }

    pub async fn request_password_reset(&self, email: String) -> Result<(), AuthError> {
        self.request_verification(email, VerificationPurpose::ResetPassword)
            .await
    }

    pub async fn request_email_change(
        &self,
        principal: &Principal,
        new_email: String,
        password: String,
    ) -> Result<(), AuthError> {
        // 1. Require the current password before issuing a change-email token.
        let email = validation::email(&new_email)?;
        validation::existing_password(&password)?;

        self.limits
            .check(
                "email-change",
                &principal.session()?.user_id.to_string(),
                3,
                900,
            )
            .await?;

        let user = users::get_user(&self.pool, principal.session()?.user_id)
            .await?
            .ok_or(AuthError::Unauthorized)?;
        let stored_hash = user.password_hash.clone();

        if !self.passwords.verify(password, stored_hash.clone()).await? {
            return Err(AuthError::InvalidCredentials);
        }

        if users::get_user_by_email(&self.pool, &email)
            .await?
            .is_some()
        {
            return Err(AuthError::Conflict);
        }

        // 2. Lock before checking credentials again and replacing the pending token.
        let mut transaction = self.pool.begin().await?;
        let current = users::lock_user(&mut transaction, user.id)
            .await?
            .ok_or(AuthError::Unauthorized)?;
        current.ensure_account_available()?;

        if current.password_hash != stored_hash {
            return Err(AuthError::InvalidCredentials);
        }

        if current.email == email {
            return Err(AuthError::Validation(
                "The new email must differ from the current email",
            ));
        }

        let delivery = self
            .prepare_verification_email(
                &mut transaction,
                user.id,
                &email,
                VerificationPurpose::ChangeEmail,
                None,
            )
            .await?;
        self.webhooks
            .user_event(&mut transaction, Event::UserEmailChangeRequested, user.id)
            .await?;
        transaction.commit().await?;

        self.queue_verification_email(delivery);

        Ok(())
    }

    pub async fn verify_email(&self, raw_token: String) -> Result<(), AuthError> {
        self.confirm_verification(raw_token, VerificationPurpose::VerifyEmail)
            .await
    }

    pub async fn verify_email_change(&self, raw_token: String) -> Result<(), AuthError> {
        self.confirm_verification(raw_token, VerificationPurpose::ChangeEmail)
            .await
    }

    pub async fn review_login_ip(&self, raw_token: String) -> Result<String, AuthError> {
        let hash = tokens::verification_hash(&raw_token).ok_or(AuthError::InvalidToken)?;
        let token = verification_tokens::find_verification_token(
            &self.pool,
            &hash,
            VerificationPurpose::VerifyIp.as_str(),
        )
        .await?
        .ok_or(AuthError::InvalidToken)?;
        token.login_ip.ok_or(AuthError::InvalidToken)
    }

    pub async fn approve_login_ip(&self, raw_token: String) -> Result<(), AuthError> {
        self.confirm_verification(raw_token, VerificationPurpose::VerifyIp)
            .await
    }

    pub async fn reset_password(
        &self,
        raw_token: String,
        password: String,
    ) -> Result<(), AuthError> {
        self.set_password_from_link(raw_token, password, VerificationPurpose::ResetPassword)
            .await
    }

    pub async fn complete_setup(
        &self,
        raw_token: String,
        password: String,
    ) -> Result<(), AuthError> {
        self.set_password_from_link(raw_token, password, VerificationPurpose::Setup)
            .await
    }

    pub(super) async fn require_mail<'e>(
        executor: impl sqlx::Executor<'e, Database = sqlx::Postgres>,
    ) -> Result<(), AuthError> {
        if !crate::db::panel_settings::mail_enabled(executor).await? {
            return Err(AuthError::Forbidden(
                "Email delivery is off. Contact a panel administrator.",
            ));
        }
        Ok(())
    }

    pub(crate) async fn prepare_verification_email(
        &self,
        transaction: &mut Transaction<'_>,
        user_id: i64,
        email: &str,
        purpose: VerificationPurpose,
        login_ip: Option<&str>,
    ) -> Result<Email, AuthError> {
        // Check before replacing an outstanding link. Queue the email after commit.
        Self::require_mail(&mut **transaction).await?;
        let token = Token::verification()?;
        let id = self.ids.next()?;

        let issued = verification_tokens::replace_verification_token(
            transaction,
            verification_tokens::NewVerification {
                id,
                user_id,
                hash: &token.hash,
                purpose: purpose.as_str(),
                email,
                login_ip,
                lifetime_seconds: purpose.lifetime_seconds(),
            },
        )
        .await?;
        if !issued {
            return Err(AuthError::LoginEmailCooldown);
        }

        let panel = crate::db::panel_config::get_panel_config(&mut **transaction)
            .await?
            .panel_name;
        Ok(Email {
            action: purpose.template(&panel, login_ip),
            panel,
            verification_id: id,
            recipient: email.to_owned(),
            lifetime_seconds: purpose.lifetime_seconds(),
            token: Zeroizing::new(token.raw),
        })
    }

    pub(crate) fn queue_verification_email(&self, delivery: Email) -> bool {
        let action = delivery.action.path;
        if let Err(error) = self.mail.send_action(delivery) {
            // Keep recovery responses generic, including during provider outages.
            // Raw tokens are never persisted or logged; a resend issues a new one.
            tracing::error!(%error, action, "Could not deliver verification email");
            return false;
        }
        true
    }

    async fn request_verification(
        &self,
        email: String,
        purpose: VerificationPurpose,
    ) -> Result<(), AuthError> {
        let email = validation::email(&email)?;
        // Return the same disabled response whether || not this account exists.
        Self::require_mail(&self.pool).await?;
        self.limits.check(purpose.as_str(), &email, 3, 900).await?;

        let Some(user) = users::get_user_by_email(&self.pool, &email).await? else {
            return Ok(());
        };

        let mut transaction = self.pool.begin().await?;
        let Some(current) = users::lock_user(&mut transaction, user.id).await? else {
            return Ok(());
        };

        if current.ensure_account_available().is_err() || current.email != email {
            return Ok(());
        }

        let eligible = match purpose {
            VerificationPurpose::VerifyEmail => current.email_verified_at.is_none(),
            VerificationPurpose::ResetPassword => {
                current.email_verified_at.is_some() && current.password_hash.is_some()
            }
            VerificationPurpose::Setup
            | VerificationPurpose::ChangeEmail
            | VerificationPurpose::VerifyIp => false,
        };

        if !eligible {
            return Ok(());
        }

        let purpose = if current.password_hash.is_none() {
            VerificationPurpose::Setup
        } else {
            purpose
        };
        let delivery = self
            .prepare_verification_email(&mut transaction, user.id, &email, purpose, None)
            .await?;
        self.webhooks
            .user_event(
                &mut transaction,
                match purpose {
                    VerificationPurpose::VerifyEmail => Event::UserVerificationRequested,
                    VerificationPurpose::Setup => Event::UserSetupRequested,
                    _ => Event::UserPasswordResetRequested,
                },
                user.id,
            )
            .await?;
        transaction.commit().await?;

        self.queue_verification_email(delivery);

        Ok(())
    }

    async fn set_password_from_link(
        &self,
        raw_token: String,
        password: String,
        action: VerificationPurpose,
    ) -> Result<(), AuthError> {
        // 1. Reject invalid tokens before performing password work.
        validation::new_password(&password)?;

        let hash = tokens::verification_hash(&raw_token).ok_or(AuthError::InvalidToken)?;
        let purpose = action.as_str();
        let candidate = verification_tokens::find_verification_token(&self.pool, &hash, purpose)
            .await?
            .ok_or(AuthError::InvalidToken)?;
        let password_hash = self.passwords.hash(password).await?;

        // 2. Lock the owner before consuming the single-use token.
        let mut transaction = self.pool.begin().await?;
        let user = users::lock_user(&mut transaction, candidate.user_id)
            .await?
            .ok_or(AuthError::InvalidToken)?;

        let eligible = match action {
            VerificationPurpose::Setup => {
                user.password_hash.is_none() && user.email_verified_at.is_none()
            }
            VerificationPurpose::ResetPassword => {
                user.password_hash.is_some() && user.email_verified_at.is_some()
            }
            _ => false,
        };
        if user.ensure_account_available().is_err() || !eligible {
            return Err(AuthError::InvalidToken);
        }

        let token = verification_tokens::consume_verification_token(
            &mut transaction,
            user.id,
            &hash,
            purpose,
        )
        .await?
        .ok_or(AuthError::InvalidToken)?;

        if token.email != user.email {
            return Err(AuthError::InvalidToken);
        }

        // 3. Change the password and revoke every session and outstanding action token.
        if matches!(action, VerificationPurpose::Setup) {
            users::verify_email(&mut transaction, user.id).await?;
        }
        users::set_password(&mut transaction, user.id, &password_hash).await?;
        sessions::delete_all_sessions(&mut transaction, user.id).await?;
        verification_tokens::delete_user_verification_tokens(&mut transaction, user.id).await?;

        self.webhooks
            .user_event(
                &mut transaction,
                if matches!(action, VerificationPurpose::Setup) {
                    Event::UserSetupCompleted
                } else {
                    Event::UserPasswordReset
                },
                user.id,
            )
            .await?;
        transaction.commit().await?;

        Ok(())
    }

    async fn confirm_verification(
        &self,
        raw_token: String,
        purpose: VerificationPurpose,
    ) -> Result<(), AuthError> {
        let hash = tokens::verification_hash(&raw_token).ok_or(AuthError::InvalidToken)?;
        let candidate =
            verification_tokens::find_verification_token(&self.pool, &hash, purpose.as_str())
                .await?
                .ok_or(AuthError::InvalidToken)?;

        // All credential mutations lock the user first, then consume action tokens.
        let mut transaction = self.pool.begin().await?;
        let user = users::lock_user(&mut transaction, candidate.user_id)
            .await?
            .ok_or(AuthError::InvalidToken)?;

        if user.ensure_account_available().is_err() {
            return Err(AuthError::InvalidToken);
        }

        let token = verification_tokens::consume_verification_token(
            &mut transaction,
            user.id,
            &hash,
            purpose.as_str(),
        )
        .await?
        .ok_or(AuthError::InvalidToken)?;

        match purpose {
            VerificationPurpose::VerifyEmail => {
                if token.email != user.email
                    || user.email_verified_at.is_some()
                    || user.password_hash.is_none()
                {
                    return Err(AuthError::InvalidToken);
                }

                users::verify_email(&mut transaction, user.id).await?;
            }
            VerificationPurpose::ChangeEmail => {
                users::set_email(&mut transaction, user.id, &token.email).await?;
                sessions::delete_all_sessions(&mut transaction, user.id).await?;
                verification_tokens::delete_user_verification_tokens(&mut transaction, user.id)
                    .await?;
            }
            VerificationPurpose::VerifyIp => {
                if token.email != user.email
                    || user.email_verified_at.is_none()
                    || user.password_hash.is_none()
                {
                    return Err(AuthError::InvalidToken);
                }
                // The user may open the link on another device. Only trust the original login IP.
                let ip = token.login_ip.ok_or(AuthError::InvalidToken)?;
                sessions::recognize_ip(&mut transaction, user.id, &ip).await?;
            }
            VerificationPurpose::Setup | VerificationPurpose::ResetPassword => {
                return Err(AuthError::InvalidToken);
            }
        }

        self.webhooks
            .user_event(
                &mut transaction,
                match purpose {
                    VerificationPurpose::VerifyIp => Event::UserLoginIpVerified,
                    VerificationPurpose::ChangeEmail => Event::UserEmailChanged,
                    _ => Event::UserEmailVerified,
                },
                user.id,
            )
            .await?;
        transaction.commit().await?;

        Ok(())
    }
}
