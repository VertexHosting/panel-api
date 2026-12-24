use crate::webhooks::events::Event;
use crate::{
    db::{panel_api_keys, sessions, users},
    security::tokens,
    services::auth::AuthError,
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

#[derive(Clone)]
pub struct SessionService {
    pool: PgPool,
    webhooks: crate::webhooks::WebhookPublisher,
}

impl Principal {
    pub fn session(self) -> Result<UserSession, crate::services::access::AccessError> {
        match self {
            Self::User(user) => Ok(user),
            Self::PanelKey(_) => Err(crate::services::access::AccessError::Forbidden(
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

impl SessionService {
    pub fn new(pool: PgPool, webhooks: crate::webhooks::WebhookPublisher) -> Self {
        Self { pool, webhooks }
    }

    pub async fn authenticate(&self, token: &str, bearer: bool) -> Result<Login, AuthError> {
        if bearer && let Some(hash) = tokens::panel_api_key_hash(token) {
            return panel_api_keys::authenticate_panel_api_key(&self.pool, &hash)
                .await?
                .map(Login::PanelKey)
                .ok_or(AuthError::Unauthorized);
        }
        let (hash, api_key) = match tokens::session_hash(token) {
            Some(hash) => (hash, false),
            None if bearer => (
                tokens::api_key_hash(token).ok_or(AuthError::Unauthorized)?,
                true,
            ),
            None => return Err(AuthError::Unauthorized),
        };
        sessions::authenticate_session(&self.pool, &hash, api_key)
            .await?
            .map(Login::User)
            .ok_or(AuthError::Unauthorized)
    }

    pub async fn list_sessions(&self, principal: &Principal) -> Result<Vec<Session>, AuthError> {
        Ok(sessions::list_sessions(&self.pool, principal.session()?.user_id).await?)
    }

    pub async fn revoke_session(
        &self,
        principal: &Principal,
        session_id: i64,
    ) -> Result<(), AuthError> {
        let mut tx = self.pool.begin().await?;
        let user_id = principal.session()?.user_id;
        let deleted = sessions::delete_session(&mut *tx, user_id, session_id).await?;

        if !deleted {
            return Err(AuthError::SessionNotFound);
        }

        let event = if session_id == principal.session()?.session_id {
            Event::UserLoggedOut
        } else {
            Event::UserSessionRevoked
        };
        self.webhooks.user_event(&mut tx, event, user_id).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn revoke_all_sessions(&self, principal: &Principal) -> Result<(), AuthError> {
        let mut transaction = self.pool.begin().await?;
        let user = users::lock_user(&mut transaction, principal.session()?.user_id)
            .await?
            .ok_or(AuthError::Unauthorized)?;
        user.ensure_account_available()?;

        sessions::revoke_logins(&mut transaction, principal.session()?.user_id).await?;
        self.webhooks
            .user_event(&mut transaction, Event::UserSessionsRevoked, user.id)
            .await?;
        transaction.commit().await?;

        Ok(())
    }
}
