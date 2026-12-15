use crate::{
    db::auth::{self, sessions, users},
    security::tokens,
    services::{accounts::ensure_available, error::Error},
};
use sqlx::PgPool;

pub use sessions::{Principal, Session};

#[derive(Clone)]
pub struct SessionService {
    pool: PgPool,
}

impl SessionService {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn authenticate(&self, token: &str) -> Result<Principal, Error> {
        let hash = tokens::session_hash(token).ok_or(Error::Unauthorized)?;

        sessions::authenticate(&self.pool, &hash)
            .await?
            .ok_or(Error::Unauthorized)
    }

    pub async fn list(&self, principal: &Principal) -> Result<Vec<Session>, Error> {
        Ok(sessions::list(&self.pool, principal.user_id).await?)
    }

    pub async fn revoke(&self, principal: &Principal, session_id: i64) -> Result<(), Error> {
        let deleted = sessions::delete_one(&self.pool, principal.user_id, session_id).await?;

        if !deleted {
            return Err(Error::SessionNotFound);
        }

        Ok(())
    }

    pub async fn revoke_all(&self, principal: &Principal) -> Result<(), Error> {
        let mut transaction = auth::begin(&self.pool).await?;
        let user = users::lock(&mut transaction, principal.user_id)
            .await?
            .ok_or(Error::Unauthorized)?;
        ensure_available(&user)?;

        sessions::delete_all(&mut transaction, principal.user_id).await?;
        transaction.commit().await?;

        Ok(())
    }
}
