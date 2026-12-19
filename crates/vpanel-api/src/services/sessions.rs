use crate::{
    db::auth::{self, panel_api_keys, sessions, users},
    security::tokens,
    services::{accounts::ensure_available, error::Error},
};
use sqlx::PgPool;

pub use sessions::{Session, UserSession};

#[derive(Clone)]
pub enum Login {
    User(sessions::Login),
    PanelKey(panel_api_keys::Grant),
}

// Keep just the reference to the original credential for later authorization.
#[derive(Clone, Copy)]
pub enum Principal {
    User(UserSession),
    PanelKey(i64),
}

impl Principal {
    pub fn session(self) -> Result<UserSession, crate::services::access::Error> {
        match self {
            Self::User(user) => Ok(user),
            Self::PanelKey(_) => Err(crate::services::access::Error::Forbidden(
                "A user account is required",
            )),
        }
    }

    pub fn user_id(self) -> Option<i64> {
        match self {
            Self::User(user) => Some(user.user_id),
            Self::PanelKey(_) => None,
        }
    }

    pub fn panel_key_id(self) -> Option<i64> {
        match self {
            Self::User(_) => None,
            Self::PanelKey(id) => Some(id),
        }
    }
}

#[derive(Clone)]
pub struct SessionService {
    pool: PgPool,
}

impl SessionService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn authenticate(&self, token: &str, bearer: bool) -> Result<Login, Error> {
        if bearer && let Some(hash) = tokens::panel_api_key_hash(token) {
            return panel_api_keys::authenticate(&self.pool, &hash)
                .await?
                .map(Login::PanelKey)
                .ok_or(Error::Unauthorized);
        }
        let (hash, api_key) = match tokens::session_hash(token) {
            Some(hash) => (hash, false),
            None if bearer => (
                tokens::api_key_hash(token).ok_or(Error::Unauthorized)?,
                true,
            ),
            None => return Err(Error::Unauthorized),
        };
        sessions::authenticate(&self.pool, &hash, api_key)
            .await?
            .map(Login::User)
            .ok_or(Error::Unauthorized)
    }

    pub async fn list(&self, principal: &Principal) -> Result<Vec<Session>, Error> {
        Ok(sessions::list(&self.pool, principal.session()?.user_id).await?)
    }

    pub async fn revoke(&self, principal: &Principal, session_id: i64) -> Result<(), Error> {
        let deleted =
            sessions::delete_one(&self.pool, principal.session()?.user_id, session_id).await?;

        if !deleted {
            return Err(Error::SessionNotFound);
        }

        Ok(())
    }

    pub async fn revoke_all(&self, principal: &Principal) -> Result<(), Error> {
        let mut transaction = auth::begin(&self.pool).await?;
        let user = users::lock(&mut transaction, principal.session()?.user_id)
            .await?
            .ok_or(Error::Unauthorized)?;
        ensure_available(&user)?;

        sessions::revoke_logins(&mut transaction, principal.session()?.user_id).await?;
        transaction.commit().await?;

        Ok(())
    }
}
