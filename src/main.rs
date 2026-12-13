mod api;
mod config;
mod db;
mod handlers;
mod response;
mod services;
mod state;

use anyhow::{Context, Result};
use config::Config;
use state::AppState;
use tokio::{net::TcpListener, signal};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    let config = Config::load()?;
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("api=info,tower_http=info")),
        )
        .init();
    let pool = db::connect(&config).await?;
    let app = api::routes(AppState::new(pool.clone()));
    let listener = TcpListener::bind(config.api_host)
        .await
        .context("Could not bind API listener")?;
    tracing::info!(address = %listener.local_addr()?, "Panel API listening");
    let result = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown())
        .await;
    pool.close().await;
    result.context("API server failed")
}

async fn shutdown() {
    #[cfg(unix)]
    {
        let mut term = signal::unix::signal(signal::unix::SignalKind::terminate())
            .expect("Could not register SIGTERM");
        tokio::select! {
            _ = signal::ctrl_c() => {},
            _ = term.recv() => {},
        }
    }
    #[cfg(not(unix))]
    signal::ctrl_c().await.expect("Could not register Ctrl+C");
    tracing::info!("Shutting down");
}
