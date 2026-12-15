mod error;
mod transport;
mod worker;

use self::transport::Transport;
use crate::config::mail::MailConfig;
use tokio::sync::mpsc;
use url::Url;

pub use self::{error::Error, worker::MailWorker};

const QUEUE_CAPACITY: usize = 32;

struct Email {
    recipient: String,
    subject: String,
    body: String,
    verification_id: i64,
}

#[derive(Clone)]
pub struct MailService {
    queue: mpsc::Sender<Email>,
    frontend_url: Url,
}

impl MailService {
    pub fn new(config: MailConfig) -> Result<(Self, MailWorker), Error> {
        let sender = format!("{} <{}>", config.sender_name, config.sender_address);
        let transport = Transport::new(config.api_key, sender)?;
        let (queue, receiver) = mpsc::channel(QUEUE_CAPACITY);

        let worker = MailWorker::start(receiver, transport);
        let service = Self {
            queue,
            frontend_url: config.frontend_url,
        };

        Ok((service, worker))
    }

    pub async fn send_action(
        &self,
        recipient: &str,
        subject: &str,
        description: &str,
        path: &str,
        token: &str,
        verification_id: i64,
    ) -> Result<(), Error> {
        let mut link = self.frontend_url.join(path)?;
        link.set_fragment(Some(&format!("token={token}")));

        let body = format!(
            "{description}\n\n{link}\n\nIf you didn't request this, you can ignore this email."
        );

        let email = Email {
            recipient: recipient.to_owned(),
            subject: subject.to_owned(),
            body,
            verification_id,
        };

        // Delivery runs separately so recovery timing does not expose provider calls.
        self.queue
            .try_send(email)
            .map_err(|_| Error::QueueUnavailable)?;

        Ok(())
    }

    #[cfg(test)]
    pub fn for_tests() -> Self {
        let (queue, _) = mpsc::channel(QUEUE_CAPACITY);

        Self {
            queue,
            frontend_url: Url::parse("http://localhost:3000/").unwrap(),
        }
    }
}
