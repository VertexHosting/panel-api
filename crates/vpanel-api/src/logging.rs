use std::{
    io::{self, IsTerminal},
    net::SocketAddr,
    time::Duration,
};
use tracing_subscriber::EnvFilter;

const BANNER: &str = r"           _ \                      |
 \ \   /  |   |  _` |  __ \    _ \  |
  \ \ /   ___/  (   |  |   |   __/  |
   \_/   _|    \__,_| _|  _| \___| _|";

pub fn initialize() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("vpanel_api=info,tower_http=info"));

    tracing_subscriber::fmt()
        .compact()
        .with_target(false)
        .with_ansi(io::stderr().is_terminal())
        .with_writer(io::stderr)
        .with_env_filter(filter)
        .init();
}

pub fn ready(address: SocketAddr, elapsed: Duration) {
    tracing::info!(
        "Startup complete in {:.0} ms",
        elapsed.as_secs_f64() * 1000.0
    );
    let protocol = "http";
    tracing::info!("API listening at {protocol}://{address}");

    if io::stderr().is_terminal() {
        eprintln!("\n\x1b[36m{BANNER}\x1b[0m\n");
    } else {
        eprintln!("\n{BANNER}\n");
    }
}
