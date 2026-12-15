//! Vertex Panel Theme v1. Packages are inspected in memory, never extracted to disk.
mod archive;
mod assets;
pub mod css;

pub use archive::{MAX_ENTRIES, MAX_EXPANDED, build};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_PACKAGE_BYTES: u64 = 10_000_000;

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct Error(pub String);

fn invalid(message: impl Into<String>) -> Error {
    Error(message.into())
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub name: String,
    pub author: String,
    pub version: String,
    pub format_version: u32,
    pub extends: String,
}

impl Manifest {
    fn read(bytes: &[u8]) -> Result<Self, Error> {
        let manifest: Self = serde_json::from_slice(bytes)
            .map_err(|error| invalid(format!("Invalid manifest.json: {error}")))?;

        if manifest.format_version != 1 {
            return Err(invalid("Expected format_version 1"));
        }
        if !matches!(manifest.extends.as_str(), "desktop" | "studio" | "cloud") {
            return Err(invalid("Extend desktop, studio or cloud"));
        }

        for (field, value, limit) in [
            ("name", &manifest.name, 64),
            ("author", &manifest.author, 100),
            ("version", &manifest.version, 32),
        ] {
            if value.trim().is_empty()
                || value.trim() != value
                || value.chars().count() > limit
                || value.chars().any(char::is_control)
            {
                return Err(invalid(format!("Invalid {field} in manifest.json")));
            }
        }
        Ok(manifest)
    }
}

pub struct Asset {
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

pub struct Theme {
    pub manifest: Manifest,
    /// The editor must preserve comments and original URL spelling.
    pub source: String,
    pub css: String,
    pub assets: BTreeMap<String, Asset>,
}

impl Theme {
    pub fn read(package: &[u8]) -> Result<Self, Error> {
        let mut files = archive::read(package)?;
        let manifest = Manifest::read(
            &files
                .remove("manifest.json")
                .ok_or_else(|| invalid("Missing manifest.json at the package root"))?,
        )?;
        let source = files
            .remove("theme.css")
            .ok_or_else(|| invalid("Missing theme.css at the package root"))?;
        let source = String::from_utf8(source).map_err(|_| invalid("Use UTF-8 for theme.css"))?;
        let css = css::rewrite(&source, &files)?;
        let assets = assets::validate(files)?;

        Ok(Self {
            manifest,
            source,
            css,
            assets,
        })
    }
}
