mod api;
mod cli;
mod config;
mod db;
mod error;
mod logging;
mod permissions;
mod response;
mod server;
mod state;
mod types;

mod extractors;
mod integrations;
mod security;

mod handlers;
mod services;

use cli::Command;
use config::Config;
use error::{Error, Result};
use services::{Services, access::AccessService, ids::IdService, roles::RoleService};
use std::time::Instant;
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<()> {
    let command = Command::parse()?;

    if matches!(command, Command::Help) {
        Command::print_help();
        return Ok(());
    }

    let started = Instant::now();

    // 1. Load configuration and initialize logging.
    let config = Config::load()?;
    logging::initialize();

    tracing::info!("Starting vPanel API v{}", env!("CARGO_PKG_VERSION"));
    tracing::info!("Configuration loaded");

    // 2. Prepare the database before acquiring a snowflake worker lease.
    let pool = db::connect(&config).await?;

    tracing::info!(max_connections = %config.db_max_connections, "PostgreSQL connected");

    db::migrations::run(&pool).await?;

    // 3. Initialize the shared permission and hierarchy services.
    let (ids, mut lease) = IdService::acquire(pool.clone()).await?;
    let access = AccessService::new(pool.clone());
    let roles = RoleService::new(pool.clone(), ids.clone(), access.clone());
    roles.initialize().await?;

    if !matches!(command, Command::Serve) {
        let result = command.execute_local(&roles, &pool, &ids).await;
        let release = lease.release().await;
        pool.close().await;

        result?;
        release?;

        return Ok(());
    }

    // 4. Bind the listener and initialize application services.
    let listener = TcpListener::bind(config.api_host)
        .await
        .map_err(Error::Bind)?;

    let asset_listener = match config.extension_host {
        Some(address) => {
            let listener = TcpListener::bind(address).await.map_err(Error::Bind)?;
            tracing::info!(%address, "Extension asset listener ready");
            Some(listener)
        }
        None => None,
    };

    let encryption = services::encryption::EncryptionService::new(config.encryption);
    services::panel_settings::initialize(&pool, &ids, &encryption).await?;
    let (mail, mut mail_worker) =
        integrations::mail::MailService::new(pool.clone(), encryption.clone())?;
    let passwords = security::passwords::PasswordService::new()
        .await
        .map_err(services::auth::Error::from)?;

    let services = Services::new(
        pool.clone(),
        ids,
        passwords,
        mail,
        access,
        roles,
        encryption,
    );
    services.panel_config.initialize().await?;
    let verified = services.vnodes.verify_credentials().await?;

    tracing::info!(
        key_id = services.encryption.active_key_id(),
        vnodes = verified,
        "Encrypted vNode credentials verified"
    );
    let monitoring = tokio::spawn(services.vnodes.clone().monitor_nodes());
    let imports = tokio::spawn(services.vnodes.clone().monitor_menu_imports());
    let state = state::new(services);

    tracing::info!("Authentication, permissions, sessions and email worker initialized");

    // 5. Build routes and serve until shutdown or worker lease loss.
    let app = api::routes(state.clone());
    let server = server::serve(listener, app, &lease, started);
    let server_result = if let Some(assets) = asset_listener {
        tokio::select! {
            result = server => result,
            result = axum::serve(assets, api::extensions::assets(state)) => result.map_err(Error::Serve),
        }
    } else {
        server.await
    };

    imports.abort();
    let _ = imports.await;
    monitoring.abort();
    let _ = monitoring.await;

    // 6. Release worker ownership before closing the shared pool.
    let release_result = lease.release().await;
    let mail_result = mail_worker.shutdown().await;
    pool.close().await;

    server_result?;
    release_result?;
    mail_result?;

    Ok(())
}
