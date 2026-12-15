mod consume;
mod purpose;
mod request;

use super::{AuthService, Error};
use crate::{
    db::auth::{TransactionHandle, verification},
    security::tokens::Token,
};

pub use self::purpose::Purpose;

pub(crate) struct Delivery {
    panel: String,
    id: i64,
    email: String,
    token: String,
    purpose: Purpose,
}

impl AuthService {
    pub(super) async fn require_mail<'e>(
        executor: impl sqlx::Executor<'e, Database = sqlx::Postgres>,
    ) -> Result<(), Error> {
        if !crate::db::panel_settings::mail_enabled(executor).await? {
            return Err(Error::Forbidden(
                "Email delivery is off. Contact a panel administrator.",
            ));
        }
        Ok(())
    }

    pub(crate) async fn issue_verification(
        &self,
        transaction: &mut TransactionHandle<'_>,
        user_id: i64,
        email: &str,
        purpose: Purpose,
    ) -> Result<Delivery, Error> {
        // Keep account changes and token replacement from committing without delivery.
        Self::require_mail(&mut **transaction).await?;
        let token = Token::verification()?;
        let id = self.ids.next()?;

        verification::replace(
            transaction,
            verification::NewVerification {
                id,
                user_id,
                hash: &token.hash,
                purpose: purpose.as_str(),
                email,
                lifetime_seconds: purpose.lifetime_seconds(),
            },
        )
        .await?;

        Ok(Delivery {
            panel: crate::db::panel_config::current(&mut **transaction)
                .await?
                .panel_name,
            id,
            email: email.to_owned(),
            token: token.raw,
            purpose,
        })
    }

    pub(crate) async fn deliver_verification(&self, delivery: Delivery) -> bool {
        let purpose = delivery.purpose;

        let result = self
            .mail
            .send_action(
                &delivery.email,
                &purpose.subject(&delivery.panel),
                &format!("{}\n\n{}", delivery.panel, purpose.description()),
                purpose.path(),
                &delivery.token,
                delivery.id,
            )
            .await;

        if let Err(error) = result {
            // Keep recovery responses generic, including during provider outages.
            // Raw tokens are never persisted or logged; a resend issues a new one.
            tracing::error!(%error, purpose = purpose.as_str(), "Could not deliver verification email");
            return false;
        }
        true
    }
}
