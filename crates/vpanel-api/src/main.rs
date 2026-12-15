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

    if matches!(
        command,
        Command::BootstrapOwner(_) | Command::TransferOwner { .. }
    ) {
        let result = command.execute_local(&roles).await;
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

    let frontend_origin = config
        .mail
        .frontend_url
        .origin()
        .ascii_serialization()
        .parse()
        .map_err(|_| Error::Configuration("Invalid FRONTEND_URL origin"))?;

    let (mail, mut mail_worker) = integrations::mail::MailService::new(config.mail)?;
    let passwords = security::passwords::PasswordService::new()
        .await
        .map_err(services::auth::Error::from)?;

    let encryption = services::encryption::EncryptionService::new(config.encryption);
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
    let state = state::new(services);

    tracing::info!("Authentication, permissions, sessions and Resend email worker initialized");

    // 5. Build routes and serve until shutdown or worker lease loss.
    let app = api::routes(state, frontend_origin);
    let server_result = server::serve(listener, app, &lease, started).await;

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
