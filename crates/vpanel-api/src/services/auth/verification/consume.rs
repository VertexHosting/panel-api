use super::Purpose;
use crate::{
    db::auth::{self, sessions, users, verification},
    security::tokens,
    services::auth::{AuthService, Error, ensure_available, validation},
};

impl AuthService {
    pub async fn verify_email(&self, raw_token: String) -> Result<(), Error> {
        self.confirm_email(raw_token, Purpose::VerifyEmail).await
    }

    pub async fn verify_email_change(&self, raw_token: String) -> Result<(), Error> {
        self.confirm_email(raw_token, Purpose::ChangeEmail).await
    }

    pub async fn reset_password(&self, raw_token: String, password: String) -> Result<(), Error> {
        self.set_password_from_link(raw_token, password, Purpose::ResetPassword)
            .await
    }

    pub async fn complete_setup(&self, raw_token: String, password: String) -> Result<(), Error> {
        self.set_password_from_link(raw_token, password, Purpose::Setup)
            .await
    }

    async fn set_password_from_link(
        &self,
        raw_token: String,
        password: String,
        action: Purpose,
    ) -> Result<(), Error> {
        // 1. Reject invalid tokens before performing password work.
        validation::new_password(&password)?;

        let hash = tokens::verification_hash(&raw_token).ok_or(Error::InvalidToken)?;
        let purpose = action.as_str();
        let candidate = verification::find(&self.pool, &hash, purpose)
            .await?
            .ok_or(Error::InvalidToken)?;
        let password_hash = self.passwords.hash(password).await?;

        // 2. Lock the owner before consuming the single-use token.
        let mut transaction = auth::begin(&self.pool).await?;
        let user = users::lock(&mut transaction, candidate.user_id)
            .await?
            .ok_or(Error::InvalidToken)?;

        let eligible = match action {
            Purpose::Setup => user.password_hash.is_none() && user.email_verified_at.is_none(),
            Purpose::ResetPassword => {
                user.password_hash.is_some() && user.email_verified_at.is_some()
            }
            _ => false,
        };
        if ensure_available(&user).is_err() || !eligible {
            return Err(Error::InvalidToken);
        }

        let token = verification::consume(&mut transaction, user.id, &hash, purpose)
            .await?
            .ok_or(Error::InvalidToken)?;

        if token.email != user.email {
            return Err(Error::InvalidToken);
        }

        // 3. Change the password and revoke every session and outstanding action token.
        if matches!(action, Purpose::Setup) {
            users::verify_email(&mut transaction, user.id).await?;
        }
        users::set_password(&mut transaction, user.id, &password_hash).await?;
        sessions::delete_all(&mut transaction, user.id).await?;
        verification::delete_for_user(&mut transaction, user.id).await?;

        transaction.commit().await?;

        Ok(())
    }

    async fn confirm_email(&self, raw_token: String, purpose: Purpose) -> Result<(), Error> {
        let hash = tokens::verification_hash(&raw_token).ok_or(Error::InvalidToken)?;
        let candidate = verification::find(&self.pool, &hash, purpose.as_str())
            .await?
            .ok_or(Error::InvalidToken)?;

        // All credential mutations lock the user first, then consume action tokens.
        let mut transaction = auth::begin(&self.pool).await?;
        let user = users::lock(&mut transaction, candidate.user_id)
            .await?
            .ok_or(Error::InvalidToken)?;

        if ensure_available(&user).is_err() {
            return Err(Error::InvalidToken);
        }

        let token = verification::consume(&mut transaction, user.id, &hash, purpose.as_str())
            .await?
            .ok_or(Error::InvalidToken)?;

        match purpose {
            Purpose::VerifyEmail => {
                if token.email != user.email
                    || user.email_verified_at.is_some()
                    || user.password_hash.is_none()
                {
                    return Err(Error::InvalidToken);
                }

                users::verify_email(&mut transaction, user.id).await?;
            }
            Purpose::ChangeEmail => {
                users::set_email(&mut transaction, user.id, &token.email).await?;
                sessions::delete_all(&mut transaction, user.id).await?;
                verification::delete_for_user(&mut transaction, user.id).await?;
            }
            Purpose::Setup | Purpose::ResetPassword => return Err(Error::InvalidToken),
        }

        transaction.commit().await?;

        Ok(())
    }
}
