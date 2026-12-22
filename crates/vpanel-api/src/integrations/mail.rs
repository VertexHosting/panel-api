mod error;
pub(crate) mod smtp;
mod transport;
mod worker;

use self::transport::Transport;
use crate::services::encryption::EncryptionService;
use sqlx::PgPool;
use tokio::sync::mpsc;
use zeroize::Zeroizing;

pub use self::{error::MailError, worker::MailWorker};

const QUEUE_CAPACITY: usize = 32;

struct Email {
    recipient: String,
    subject: String,
    body: String,
    path: &'static str,
    token: Zeroizing<String>,
    verification_id: i64,
}

#[derive(Clone)]
pub struct MailService {
    queue: mpsc::Sender<Email>,
}

impl MailService {
    pub fn new(
        pool: PgPool,
        encryption: EncryptionService,
    ) -> Result<(Self, MailWorker), MailError> {
        let transport = Transport::new(pool, encryption)?;
        let (queue, receiver) = mpsc::channel(QUEUE_CAPACITY);

        let worker = MailWorker::start(receiver, transport);
        Ok((Self { queue }, worker))
    }

    pub async fn send_action(
        &self,
        recipient: &str,
        subject: &str,
        body: &str,
        path: &'static str,
        token: &str,
        verification_id: i64,
    ) -> Result<(), MailError> {
        let email = Email {
            recipient: recipient.to_owned(),
            subject: subject.to_owned(),
            body: body.to_owned(),
            path,
            token: Zeroizing::new(token.to_owned()),
            verification_id,
        };

        // Delivery runs separately so recovery timing does not expose provider calls.
        self.queue
            .try_send(email)
            .map_err(|_| MailError::QueueUnavailable)?;

        Ok(())
    }

    #[cfg(test)]
    pub fn for_tests() -> Self {
        let (queue, _) = mpsc::channel(QUEUE_CAPACITY);

        Self { queue }
    }
}
