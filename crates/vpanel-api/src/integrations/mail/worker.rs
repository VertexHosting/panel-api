use super::{Email, MailError, transport::Transport};
use std::time::Duration;
use tokio::{
    sync::{mpsc, watch},
    task::JoinHandle,
    time::timeout,
};

const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(45);

pub struct MailWorker {
    stop: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl MailWorker {
    pub(super) fn start(receiver: mpsc::Receiver<Email>, transport: Transport) -> Self {
        let (stop, signal) = watch::channel(false);
        let task = tokio::spawn(run(receiver, signal, transport));

        Self { stop, task }
    }

    pub async fn shutdown(&mut self) -> Result<(), MailError> {
        let _ = self.stop.send(true);

        timeout(SHUTDOWN_TIMEOUT, &mut self.task)
            .await
            .map_err(|_| MailError::ShutdownTimeout)??;

        Ok(())
    }
}

impl Drop for MailWorker {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn run(
    mut receiver: mpsc::Receiver<Email>,
    mut stop: watch::Receiver<bool>,
    transport: Transport,
) {
    loop {
        let email = tokio::select! {
            _ = stop.wait_for(|stop| *stop) => {
                receiver.close();
                break;
            }
            email = receiver.recv() => email,
        };

        let Some(email) = email else { return };
        transport.deliver(email).await;
    }

    while let Some(email) = receiver.recv().await {
        transport.deliver(email).await;
    }
}
