use super::Purpose;
use crate::{
    db::auth::{self, users},
    services::{
        auth::{AuthService, Error, ensure_available, validation},
        sessions::Principal,
    },
};

impl AuthService {
    pub async fn resend_verification(&self, email: String) -> Result<(), Error> {
        self.request_verification(email, Purpose::VerifyEmail).await
    }

    pub async fn request_password_reset(&self, email: String) -> Result<(), Error> {
        self.request_verification(email, Purpose::ResetPassword)
            .await
    }

    pub async fn request_email_change(
        &self,
        principal: &Principal,
        new_email: String,
        password: String,
    ) -> Result<(), Error> {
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

        let user = users::by_id(&self.pool, principal.session()?.user_id)
            .await?
            .ok_or(Error::Unauthorized)?;
        let stored_hash = user.password_hash.clone();

        if !self.passwords.verify(password, stored_hash.clone()).await? {
            return Err(Error::InvalidCredentials);
        }

        if users::by_email(&self.pool, &email).await?.is_some() {
            return Err(Error::Conflict);
        }

        // 2. Lock before checking credentials again and replacing the pending token.
        let mut transaction = auth::begin(&self.pool).await?;
        let current = users::lock(&mut transaction, user.id)
            .await?
            .ok_or(Error::Unauthorized)?;
        ensure_available(&current)?;

        if current.password_hash != stored_hash {
            return Err(Error::InvalidCredentials);
        }

        if current.email == email {
            return Err(Error::Validation(
                "The new email must differ from the current email",
            ));
        }

        let delivery = self
            .issue_verification(&mut transaction, user.id, &email, Purpose::ChangeEmail)
            .await?;
        transaction.commit().await?;

        self.deliver_verification(delivery).await;

        Ok(())
    }

    async fn request_verification(&self, email: String, purpose: Purpose) -> Result<(), Error> {
        let email = validation::email(&email)?;
        // Return the same disabled response whether or not this account exists.
        Self::require_mail(&self.pool).await?;
        self.limits.check(purpose.as_str(), &email, 3, 900).await?;

        let Some(user) = users::by_email(&self.pool, &email).await? else {
            return Ok(());
        };

        let mut transaction = auth::begin(&self.pool).await?;
        let Some(current) = users::lock(&mut transaction, user.id).await? else {
            return Ok(());
        };

        if ensure_available(&current).is_err() || current.email != email {
            return Ok(());
        }

        let eligible = match purpose {
            Purpose::VerifyEmail => current.email_verified_at.is_none(),
            Purpose::ResetPassword => {
                current.email_verified_at.is_some() && current.password_hash.is_some()
            }
            Purpose::Setup | Purpose::ChangeEmail => false,
        };

        if !eligible {
            return Ok(());
        }

        let purpose = if current.password_hash.is_none() {
            Purpose::Setup
        } else {
            purpose
        };
        let delivery = self
            .issue_verification(&mut transaction, user.id, &email, purpose)
            .await?;
        transaction.commit().await?;

        self.deliver_verification(delivery).await;

        Ok(())
    }
}
