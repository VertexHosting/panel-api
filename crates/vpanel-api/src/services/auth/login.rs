use super::{AuthService, Error, ensure_available, validation};
use crate::{
    db::auth::{self, sessions, users},
    security::tokens::Token,
};
use chrono::{DateTime, Utc};

pub struct Input {
    pub email: String,
    pub password: String,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
}

pub struct Output {
    pub token: String,
    pub session_id: i64,
    pub expires_at: DateTime<Utc>,
}

impl AuthService {
    pub async fn login(&self, input: Input) -> Result<Output, Error> {
        // 1. Verify credentials using the same expensive path for unknown accounts.
        let email = validation::email(&input.email)?;
        validation::existing_password(&input.password)?;

        self.limits.check("login-email", &email, 10, 900).await?;

        let user = users::by_email(&self.pool, &email).await?;
        let stored_hash = user.as_ref().and_then(|user| user.password_hash.clone());
        let valid = self
            .passwords
            .verify(input.password, stored_hash.clone())
            .await?;

        if !valid {
            return Err(Error::InvalidCredentials);
        }

        let user = user.ok_or(Error::InvalidCredentials)?;

        // 2. Lock the account to serialize login against password resets and deletion.
        let mut transaction = auth::begin(&self.pool).await?;
        let current = users::lock(&mut transaction, user.id)
            .await?
            .ok_or(Error::InvalidCredentials)?;

        if ensure_available(&current).is_err()
            || current.password_hash != stored_hash
            || current.email != email
        {
            return Err(Error::InvalidCredentials);
        }

        if current.email_verified_at.is_none() {
            return Err(Error::EmailUnverified);
        }

        // 3. Persist only the token hash; the raw bearer token leaves here once.
        sessions::prune(&mut transaction, current.id).await?;

        let token = Token::session()?;
        let session = sessions::create(
            &mut transaction,
            sessions::NewSession {
                id: self.ids.next()?,
                user_id: current.id,
                hash: &token.hash,
                ip: input.ip.as_deref(),
                user_agent: input.user_agent.as_deref(),
            },
        )
        .await?;

        transaction.commit().await?;

        Ok(Output {
            token: token.raw,
            session_id: session.id,
            expires_at: session.expires_at,
        })
    }
}
