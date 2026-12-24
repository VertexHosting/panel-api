mod error;
pub(crate) mod smtp;
mod template;
mod transport;
mod worker;

use self::transport::Transport;
use crate::services::encryption::EncryptionService;
use sqlx::PgPool;
use tokio::sync::mpsc;
use zeroize::Zeroizing;

pub use self::{error::MailError, worker::MailWorker};
pub(crate) use template::ActionTemplate;

const QUEUE_CAPACITY: usize = 32;

pub(crate) struct Email {
    pub recipient: String,
    pub panel: String,
    pub action: ActionTemplate,
    pub lifetime_seconds: i32,
    pub token: Zeroizing<String>,
    pub verification_id: i64,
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

    pub(crate) fn send_action(&self, email: Email) -> Result<(), MailError> {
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
