use crate::{
    error::{AppError, Result},
    logging,
    services::ids::{IdError, WorkerLease},
};
use axum::Router;
use std::{io, net::SocketAddr, time::Instant};
use tokio::{net::TcpListener, signal, sync::oneshot};

pub async fn serve(
    listener: TcpListener,
    app: Router,
    lease: &WorkerLease,
    started: Instant,
) -> Result<()> {
    let address = listener.local_addr().map_err(AppError::ListenerAddress)?;

    let lease_loss = lease.wait_for_loss();
    let (shutdown_sender, mut shutdown_receiver) = oneshot::channel();

    logging::ready(address, started.elapsed());

    let server_result = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        let shutdown_result = tokio::select! {
            result = shutdown_signal() => result,

            _ = lease_loss => {
                tracing::error!("Stopping API after snowflake worker lease loss");
                Ok(())
            }
        };

        let _ = shutdown_sender.send(shutdown_result);
    })
    .await;

    // Report failures after Axum has drained existing requests.
    if lease.has_lost() {
        return Err(IdError::LeaseLost.into());
    }

    server_result.map_err(AppError::Serve)?;

    if let Ok(shutdown_result) = shutdown_receiver.try_recv() {
        shutdown_result.map_err(AppError::Shutdown)?;
    }

    Ok(())
}

async fn shutdown_signal() -> io::Result<()> {
    #[cfg(unix)]
    {
        let mut terminate = signal::unix::signal(signal::unix::SignalKind::terminate())?;

        tokio::select! {
            result = signal::ctrl_c() => result?,
            _ = terminate.recv() => {},
        }
    }

    #[cfg(not(unix))]
    signal::ctrl_c().await?;

    tracing::info!("Shutting down");

    Ok(())
}
