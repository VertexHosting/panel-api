use super::{Error, MailResult, UserService};
use crate::{
    db::{
        Transaction,
        auth::{sessions, verification},
    },
    permissions::Permission,
    services::{auth::verification::Purpose, sessions::Principal},
};

impl UserService {
    pub(super) async fn invalidate(tx: &mut Transaction<'_>, id: i64) -> Result<(), Error> {
        sessions::delete_all(tx, id).await?;
        verification::delete_for_user(tx, id).await?;
        Ok(())
    }

    pub async fn send_link(&self, principal: &Principal, id: i64) -> Result<MailResult, Error> {
        self.auth
            .limits
            .check(
                "admin-send-link",
                &format!("{}:{id}", principal.session()?.user_id),
                3,
                900,
            )
            .await?;
        let (mut tx, user) = self
            .target(principal, id, Permission::UsersSendReset)
            .await?;
        if user.acc_disabled_at.is_some() {
            return Err(Error::Forbidden(
                "Enable this account before sending a link",
            ));
        }
        let purpose = if user.password_hash.is_none() {
            Purpose::Setup
        } else if user.email_verified_at.is_none() {
            Purpose::VerifyEmail
        } else {
            Purpose::ResetPassword
        };

        let delivery = self
            .auth
            .issue_verification(&mut tx, id, &user.email, purpose)
            .await?;
        self.commit(tx, principal, id, "user.link_requested")
            .await?;
        Ok(MailResult {
            id: id.to_string(),
            email_queued: Some(self.auth.deliver_verification(delivery).await),
        })
    }

    pub async fn sessions(
        &self,
        principal: &Principal,
        id: i64,
    ) -> Result<Vec<sessions::Session>, Error> {
        let (mut tx, _) = self
            .target(principal, id, Permission::SessionsViewAny)
            .await?;
        let sessions = sessions::list(&mut *tx, id).await?;
        tx.commit().await?;
        Ok(sessions)
    }

    pub async fn revoke(
        &self,
        principal: &Principal,
        id: i64,
        session: Option<i64>,
    ) -> Result<(), Error> {
        let (mut tx, _) = self
            .target(principal, id, Permission::SessionsRevokeAny)
            .await?;
        let action = match session {
            Some(session) => {
                if !sessions::delete_one(&mut *tx, id, session).await? {
                    return Err(Error::SessionNotFound);
                }
                "user.session_revoked"
            }
            None => {
                sessions::revoke_logins(&mut tx, id).await?;
                "user.sessions_revoked"
            }
        };
        self.commit(tx, principal, id, action).await
    }
}
