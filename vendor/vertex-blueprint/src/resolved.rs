use std::collections::{BTreeMap, BTreeSet};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{Error, invalid};

pub const MAX_INSTRUCTIONS_BODY: usize = 12 * 1024 * 1024;
const MAX_INSTALL_FILES: usize = 64;
const MAX_INSTALL_BYTES: usize = 8 * 1024 * 1024;
const MAX_ASSET_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Instructions {
    pub blueprint: BlueprintReference,
    pub installation: Option<ResolvedInstallation>,
    pub application: Option<ResolvedApplication>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub applications: Vec<ResolvedApplication>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlueprintReference {
    pub identifier: String,
    pub version: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvedInstallation {
    pub script: String,
    #[serde(default = "shell")]
    pub shell: String,
    #[serde(default = "timeout")]
    pub timeout_seconds: u32,
    #[serde(default)]
    pub environment: BTreeMap<String, String>,
    #[serde(default)]
    pub assets: Vec<InstallAsset>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstallAsset {
    pub path: String,
    pub data_base64: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvedApplication {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub working_directory: String,
    pub user: Option<String>,
    pub group: Option<String>,
    #[serde(default)]
    pub environment: BTreeMap<String, String>,
    pub stop_command: Option<String>,
    #[serde(default)]
    pub start_automatically: bool,
}

pub(crate) fn shell() -> String {
    "/bin/sh".into()
}
pub(crate) fn timeout() -> u32 {
    600
}

pub(crate) fn absolute(path: &str) -> bool {
    path.starts_with('/') && !path.chars().any(char::is_control)
}

pub(crate) fn valid_identifier(identifier: &str) -> bool {
    identifier.len() <= 128
        && identifier.contains('.')
        && identifier.split('.').all(|segment| {
            !segment.is_empty()
                && segment.as_bytes()[0].is_ascii_lowercase()
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        })
}

pub(crate) fn safe_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 240
        && path.split('/').count() <= 16
        && path.split('/').all(|part| {
            !part.is_empty()
                && part.len() <= 100
                && !part.starts_with('.')
                && !part.ends_with(['.', ' '])
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_. ".contains(&byte))
                && !matches!(
                    part.split('.')
                        .next()
                        .unwrap_or("")
                        .to_ascii_uppercase()
                        .as_str(),
                    "CON"
                        | "PRN"
                        | "AUX"
                        | "NUL"
                        | "COM1"
                        | "COM2"
                        | "COM3"
                        | "COM4"
                        | "COM5"
                        | "COM6"
                        | "COM7"
                        | "COM8"
                        | "COM9"
                        | "LPT1"
                        | "LPT2"
                        | "LPT3"
                        | "LPT4"
                        | "LPT5"
                        | "LPT6"
                        | "LPT7"
                        | "LPT8"
                        | "LPT9"
                )
        })
}

pub(crate) fn env_key(key: &str) -> bool {
    let mut bytes = key.bytes();
    matches!(bytes.next(), Some(first) if first.is_ascii_alphabetic() || first == b'_')
        && key.len() <= 64
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

pub const MAX_APPLICATIONS: usize = 32;
pub const MAIN_APPLICATION: &str = "main";

pub fn valid_application_key(key: &str) -> bool {
    (1..=48).contains(&key.len())
        && key.as_bytes()[0].is_ascii_lowercase()
        && key
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_'))
}

/// Both the panel and vNode can bind menus before a guest starts. Keep the
/// original application ID for legacy packages and upgrades to a named main app.
pub fn application_id(instance_id: &str, key: &str) -> String {
    if key == MAIN_APPLICATION {
        return instance_id.to_owned();
    }
    let digest = Sha256::digest(format!("vertex.blueprint.app\0{instance_id}\0{key}"));
    hex::encode(&digest[..16])
}

impl ResolvedApplication {
    pub fn id(&self, instance_id: &str) -> String {
        application_id(instance_id, self.key.as_deref().unwrap_or(MAIN_APPLICATION))
    }

    // Validate the same graph for a package and a direct vNode request.
    pub(crate) fn ordered<'a>(
        legacy: Option<&'a Self>,
        apps: &'a [Self],
    ) -> Result<Vec<&'a Self>, Error> {
        if let Some(app) = legacy {
            if !apps.is_empty() || app.key.is_some() || !app.depends_on.is_empty() {
                return Err(invalid(
                    "Use either [application] alone or keyed [[applications]] entries",
                ));
            }
            return Ok(vec![app]);
        }

        if apps.len() > MAX_APPLICATIONS {
            return Err(invalid("A blueprint supports up to 32 applications"));
        }
        let mut by_key = BTreeMap::new();
        for app in apps {
            let key = app.key.as_deref().unwrap_or_default();
            if !valid_application_key(key) || by_key.insert(key, app).is_some() {
                return Err(invalid(format!(
                    "Missing, invalid or duplicate application key {key:?}"
                )));
            }
        }
        for (&key, app) in &by_key {
            let mut seen = BTreeSet::new();
            for dependency in &app.depends_on {
                let Some(required) = by_key.get(dependency.as_str()) else {
                    return Err(invalid(format!(
                        "{key} depends on unknown application {dependency}"
                    )));
                };
                if !seen.insert(dependency) || dependency == key {
                    return Err(invalid(format!(
                        "Invalid or duplicate dependency {dependency} for {key}"
                    )));
                }
                if !app.start_automatically || !required.start_automatically {
                    return Err(invalid(format!(
                        "Enable automatic startup for both {key} and {dependency}"
                    )));
                }
            }
        }

        let mut ordered = Vec::new();
        let mut ready = BTreeSet::new();
        while ordered.len() < apps.len() {
            let before = ordered.len();
            for app in apps {
                let key = app.key.as_deref().unwrap_or_default();
                if ready.contains(key) || !app.depends_on.iter().all(|d| ready.contains(d.as_str()))
                {
                    continue;
                }
                ready.insert(key);
                ordered.push(app);
            }
            if before == ordered.len() {
                return Err(invalid("Circular application startup dependency"));
            }
        }
        Ok(ordered)
    }
}

impl Instructions {
    pub fn ordered_applications(&self) -> Result<Vec<&ResolvedApplication>, Error> {
        ResolvedApplication::ordered(self.application.as_ref(), &self.applications)
    }

    pub fn validate(&self) -> Result<(), Error> {
        if !valid_identifier(&self.blueprint.identifier)
            || self.blueprint.version.is_empty()
            || self.blueprint.version.len() > 64
            || self.blueprint.version.chars().any(char::is_control)
        {
            return Err(invalid("Invalid blueprint identifier or version"));
        }
        if self.installation.is_none() && self.application.is_none() && self.applications.is_empty()
        {
            return Err(invalid("Provide an installation or managed application"));
        }
        if let Some(installation) = &self.installation {
            installation.decode_assets()?;
        }
        for application in self.ordered_applications()? {
            validate_identity(application.user.as_deref(), application.group.as_deref())?;
            if application.name.trim().is_empty()
                || application.name.len() > 100
                || application.name.chars().any(char::is_control)
                || application.command.trim().is_empty()
                || application.command.contains('\0')
                || !absolute(&application.working_directory)
                || application.args.iter().any(|arg| arg.contains('\0'))
                || application
                    .stop_command
                    .as_ref()
                    .is_some_and(|command| command.len() >= 8192 || command.contains('\0'))
            {
                return Err(invalid("Invalid managed application configuration"));
            }
            validate_environment(&application.environment, false)?;
            if serde_json::to_vec(application).map_or(true, |bytes| bytes.len() > 30 * 1024) {
                return Err(invalid("Managed application configuration is too large"));
            }
        }
        Ok(())
    }
}

fn validate_environment(env: &BTreeMap<String, String>, installation: bool) -> Result<(), Error> {
    let mut size = 0;
    for (key, value) in env {
        if !env_key(key) || (installation && key.starts_with("VNODE_")) || value.contains('\0') {
            return Err(invalid("Invalid environment variable name or value"));
        }
        size += key.len() + value.len();
    }
    if env.len() > 128 || size > 32 * 1024 {
        return Err(invalid("Environment variables exceed the size limit"));
    }
    Ok(())
}

impl ResolvedInstallation {
    pub fn decode_assets(&self) -> Result<Vec<(String, Vec<u8>)>, Error> {
        if self.script.is_empty() || self.script.len() > 256 * 1024 || self.script.contains('\0') {
            return Err(invalid(
                "Installation script must be UTF-8 text up to 256 KiB without NUL bytes",
            ));
        }
        if !absolute(&self.shell)
            || self.shell.len() > 256
            || !(1..=3600).contains(&self.timeout_seconds)
        {
            return Err(invalid(
                "Provide an absolute shell path and a timeout of 1–3600 seconds",
            ));
        }
        validate_environment(&self.environment, true)?;
        if self.assets.len() > MAX_INSTALL_FILES {
            return Err(invalid("Too many installation assets"));
        }
        let mut files = BTreeSet::new();
        let mut decoded = Vec::new();
        let mut size = 0;
        for asset in &self.assets {
            let path = asset.path.to_ascii_lowercase();
            if !safe_path(&asset.path)
                || !files.insert(path.clone())
                || files.iter().any(|other| {
                    other != &path
                        && (other
                            .strip_prefix(&path)
                            .is_some_and(|suffix| suffix.starts_with('/'))
                            || path
                                .strip_prefix(other)
                                .is_some_and(|suffix| suffix.starts_with('/')))
                })
            {
                return Err(invalid("Invalid or conflicting installation asset path"));
            }
            if asset.data_base64.len() > MAX_ASSET_BYTES.div_ceil(3) * 4 {
                return Err(invalid("Installation asset exceeds 4 MiB"));
            }
            let bytes = STANDARD
                .decode(&asset.data_base64)
                .map_err(|_| invalid("Invalid asset base64"))?;
            size += bytes.len();
            if bytes.len() > MAX_ASSET_BYTES || size > MAX_INSTALL_BYTES {
                return Err(invalid(
                    "Installation assets exceed 4 MiB per file or 8 MiB total",
                ));
            }
            decoded.push((asset.path.clone(), bytes));
        }
        Ok(decoded)
    }
}

/// Account names are literal guest names, never variable expressions or numeric IDs.
pub fn validate_identity(user: Option<&str>, group: Option<&str>) -> Result<(), Error> {
    if user.is_none() && group.is_some() {
        return Err(invalid("application.group requires application.user"));
    }
    for (field, name) in [("user", user), ("group", group)] {
        let Some(name) = name else { continue };
        if name == "root"
            || name.len() > 32
            || !matches!(
                name.as_bytes().first(),
                Some(b'a'..=b'z' | b'A'..=b'Z' | b'_')
            )
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        {
            return Err(invalid(format!(
                "application.{field} must be a non-root account name (1–32 ASCII letters, digits, _ or -, starting with a letter or _)"
            )));
        }
    }
    Ok(())
}
