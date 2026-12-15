use super::{AuthService, Error, validation, verification::Purpose};
use crate::db::auth::{self, users};

pub struct Input {
    pub username: String,
    pub name: String,
    pub email: String,
    pub password: String,
    pub accepted_tos_version: Option<String>,
}

impl AuthService {
    pub async fn register(&self, input: Input) -> Result<(), Error> {
        if !crate::db::panel_config::current(&self.pool)
            .await?
            .registration_enabled
        {
            return Err(Error::Forbidden("Registration is closed"));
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

        if users::by_email(&self.pool, &email).await?.is_some() {
            return Ok(());
        }

        // 3. Commit account creation and the verification token together.
        let user_id = self.ids.next()?;
        let mut transaction = auth::begin(&self.pool).await?;

        if !crate::db::panel_config::allow_registration(&mut transaction).await? {
            return Err(Error::Forbidden("Registration is closed"));
        }

        let result = users::create(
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
            if users::by_email(&self.pool, &email).await?.is_some() {
                return Ok(());
            }

            return Err(error.into());
        }

        let delivery = self
            .issue_verification(&mut transaction, user_id, &email, Purpose::VerifyEmail)
            .await?;
        transaction.commit().await?;

        // Tokens remain valid if delivery fails; the user can request a resend.
        self.deliver_verification(delivery).await;

        Ok(())
    }
}
