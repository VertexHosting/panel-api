pub mod encryption;
pub mod mail;

use crate::error::{AppError, Result};
use ipnet::IpNet;
use std::{
    env,
    net::{IpAddr, SocketAddr},
    num::NonZeroU32,
};

pub struct Config {
    pub encryption: encryption::EncryptionConfig,
    pub api_host: SocketAddr,
    pub trusted_proxies: Vec<IpNet>,
    pub extension_host: Option<SocketAddr>,
    pub database_url: String,
    pub db_max_connections: NonZeroU32,
}

impl Config {
    pub fn load() -> Result<Self> {
        // 1. Load optional local defaults without overriding the process environment.
        load_dotenv()?;

        // 2. Require a PostgreSQL connection string.
        let database_url = env::var("DB_DSN").map_err(AppError::DatabaseUrl)?;

        if !(database_url.starts_with("postgres://") || database_url.starts_with("postgresql://")) {
            return Err(AppError::InvalidDatabaseUrl);
        }

        // 3. Parse listener and connection pool settings.
        // Default port is 22016
        let api_host = setting("API_HOST", "127.0.0.1:22016")?
            .parse()
            .map_err(AppError::ApiHost)?;

        let mut trusted_proxies = Vec::new();
        let configured = setting("TRUSTED_PROXIES", "")?;
        if !configured.trim().is_empty() {
            for entry in configured.split(',') {
                let entry = entry.trim();
                let network = match entry.parse::<IpAddr>() {
                    Ok(ip) => IpNet::from(ip.to_canonical()),
                    Err(_) => entry.parse::<IpNet>().map_err(|_| {
                        AppError::Configuration(
                            "TRUSTED_PROXIES must contain comma-separated IP addresses or CIDRs",
                        )
                    })?,
                };
                if network.prefix_len() == 0 {
                    return Err(AppError::Configuration(
                        "TRUSTED_PROXIES cannot trust the entire Internet",
                    ));
                }
                trusted_proxies.push(network);
            }
        }

        // API-only replicas can leave asset serving to a different group of replicas.
        let extension_host = match setting("EXTENSION_HOST", "127.0.0.1:22018")?.as_str() {
            "off" => None,
            value => Some(value.parse().map_err(|_| {
                AppError::Configuration("EXTENSION_HOST must be an IP and port or off")
            })?),
        };

        let db_max_connections = setting("DB_MAX_CONNECTIONS", "10")?
            .parse()
            .map_err(AppError::MaxConnections)?;

        let encryption = encryption::EncryptionConfig::load()?;

        Ok(Self {
            encryption,
            api_host,
            trusted_proxies,
            extension_host,
            database_url,
            db_max_connections,
        })
    }
}

fn load_dotenv() -> Result<()> {
    match dotenvy::dotenv() {
        Ok(_) => Ok(()),
        Err(error) if error.not_found() => Ok(()),
        Err(error) => Err(AppError::Dotenv(error)),
    }
}

fn setting(name: &'static str, default: &str) -> Result<String> {
    match env::var(name) {
        Ok(value) => Ok(value),
        Err(env::VarError::NotPresent) => Ok(default.to_owned()),
        Err(source) => Err(AppError::Environment { name, source }),
    }
}
