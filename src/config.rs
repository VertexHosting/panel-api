use anyhow::{Context, Result};
use std::{env, net::SocketAddr, num::NonZeroU32};

pub struct Config {
    pub api_host: SocketAddr,
    pub database_url: String,
    pub db_max_connections: NonZeroU32,
}

impl Config {
    pub fn load() -> Result<Self> {
        match dotenvy::dotenv() {
            Ok(_) => {}
            Err(e) if e.not_found() => {}
            Err(_) => anyhow::bail!("Could not read .env. Check its syntax and permissions"),
        }

        let database_url = env::var("DATABASE_URL").context("DATABASE_URL is required")?;
        anyhow::ensure!(
            database_url.starts_with("postgres://") || database_url.starts_with("postgresql://"),
            "DATABASE_URL must be a PostgreSQL URL"
        );
        Ok(Self {
            database_url,
            api_host: setting("API_HOST", "127.0.0.1:8080")?
                .parse()
                .context("API_HOST must be an IP and port")?,
            db_max_connections: setting("DB_MAX_CONNECTIONS", "10")?
                .parse()
                .context("DB_MAX_CONNECTIONS must be a positive integer")?,
        })
    }
}

fn setting(name: &str, default: &str) -> Result<String> {
    match env::var(name) {
        Ok(value) => Ok(value),
        Err(env::VarError::NotPresent) => Ok(default.to_owned()),
        Err(e) => Err(e).with_context(|| format!("Invalid {name}")),
    }
}
