use crate::error::{Error, Result};

pub enum Command {
    Serve,
    BootstrapOwner(String),
    TransferOwner { from: String, to: String },
    Help,
}

impl Command {
    pub fn parse() -> Result<Self> {
        let arguments: Vec<_> = std::env::args().skip(1).collect();

        match arguments.as_slice() {
            [] => Ok(Self::Serve),
            [command] if command == "--help" || command == "-h" => Ok(Self::Help),
            [command, email] if command == "--bootstrap-owner" => {
                Ok(Self::BootstrapOwner(email.clone()))
            }
            [command, from, to] if command == "--transfer-owner" => Ok(Self::TransferOwner {
                from: from.clone(),
                to: to.clone(),
            }),
            _ => Err(Error::Configuration(
                "Invalid arguments; use --help for available commands",
            )),
        }
    }

    pub async fn execute_local(&self, roles: &crate::services::roles::RoleService) -> Result<()> {
        match self {
            Self::BootstrapOwner(email) => {
                let user_id = roles.bootstrap_owner(email).await?;
                tracing::info!(%user_id, "Owner access granted by local bootstrap");
            }
            Self::TransferOwner { from, to } => {
                let user_id = roles.transfer_owner(from, to).await?;
                tracing::info!(%user_id, "Ownership transferred by local CLI");
            }
            Self::Serve | Self::Help => {
                return Err(Error::Configuration("Expected a local ownership command"));
            }
        }

        Ok(())
    }

    pub fn print_help() {
        println!(
            "vPanel API v{}\n\nUsage:\n  vpanel-api\n  vpanel-api --bootstrap-owner <verified-email>\n  vpanel-api --transfer-owner <current-owner-email> <verified-target-email>",
            env!("CARGO_PKG_VERSION")
        );
    }
}
