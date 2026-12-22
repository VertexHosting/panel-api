use super::ServiceError;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    io::{Cursor, Read, Write},
};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

pub const MAX_BYTES: usize = 10_000_000;

pub const MANIFEST_LIMIT: usize = 32 * 1024;

pub const MAX_ENTRIES: usize = 512;

const INVALID_ZIP: ServiceError = ServiceError::Validation("Expected a valid .vpx ZIP archive");

pub struct Package {
    pub manifest: Manifest,
    pub files: BTreeMap<String, Vec<u8>>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    format_version: u8,
    pub id: String,
    name: String,
    version: String,
    pages: Vec<Page>,
    slots: Vec<Slot>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Page {
    id: String,
    title: String,
    entry: String,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "slot", deny_unknown_fields)]
enum Slot {
    #[serde(rename = "workspace.navigation")]
    Navigation { label: String, page: String },
    #[serde(rename = "instance.actions")]
    Action { label: String, page: String },
    #[serde(rename = "instance.overview")]
    Card { title: String, entry: String },
}

impl Package {
    // Validate exactly the archive the editor will download or install.
    pub fn build(files: BTreeMap<String, impl AsRef<[u8]>>) -> Result<Vec<u8>, ServiceError> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (path, data) in files {
            writer
                .start_file(path, options)
                .map_err(|_| ServiceError::Validation("Invalid extension path"))?;
            writer
                .write_all(data.as_ref())
                .map_err(|_| ServiceError::Validation("Cannot write extension file"))?;
        }
        let archive = writer
            .finish()
            .map_err(|_| ServiceError::Validation("Cannot finish extension package"))?
            .into_inner();
        if archive.len() > MAX_BYTES {
            return Err(ServiceError::Validation(
                "Compressed extension exceeds 10 MB",
            ));
        }
        Self::read(&archive)?;
        Ok(archive)
    }

    pub fn read(bytes: &[u8]) -> Result<Self, ServiceError> {
        let mut files = unpack(bytes)?;
        let raw = files
            .remove("manifest.json")
            .ok_or(ServiceError::Validation("Missing manifest.json"))?;
        let manifest: Manifest = serde_json::from_slice(&raw)
            .map_err(|_| ServiceError::Validation("Invalid extension manifest or unknown slot"))?;
        if manifest.format_version != 1
            || !slug(&manifest.id)
            || !slug(&manifest.version)
            || !label(&manifest.name)
        {
            return Err(ServiceError::Validation(
                "Check the extension ID, name, version and format version",
            ));
        }
        let html =
            |entry: &str| entry.ends_with(".html") && files.contains_key(&format!("dist/{entry}"));
        let mut pages = HashSet::new();
        for page in &manifest.pages {
            if !slug(&page.id)
                || !pages.insert(&page.id)
                || !label(&page.title)
                || !html(&page.entry)
            {
                return Err(ServiceError::Validation(
                    "Invalid page, duplicate ID or missing HTML entry",
                ));
            }
        }
        let mut links = HashSet::new();
        for slot in &manifest.slots {
            let valid = match slot {
                Slot::Navigation { label: text, page } | Slot::Action { label: text, page } => {
                    label(text)
                        && pages.contains(page)
                        && links.insert((std::mem::discriminant(slot), page))
                }
                Slot::Card { title, entry } => label(title) && html(entry),
            };
            if !valid {
                return Err(ServiceError::Validation(
                    "Invalid slot, duplicate link or missing page",
                ));
            }
        }
        Ok(Self { manifest, files })
    }
}

pub fn mime(path: &str) -> Option<&'static str> {
    Some(match path.rsplit_once('.')?.1 {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "json" => "application/json",
        "png" => "image/png",
        "webp" => "image/webp",
        "jpg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "woff2" => "font/woff2",
        _ => return None,
    })
}

fn label(value: &str) -> bool {
    !value.trim().is_empty()
        && value.encode_utf16().count() <= 80
        && !value.chars().any(char::is_control)
}

fn slug(value: &str) -> bool {
    label(value)
        && !value.starts_with(['-', '.'])
        && value
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"-.".contains(&c))
}

// Inspect the ZIP32 directory before the ZIP reader allocates per-entry state.
// The reader coalesces duplicate names, so also compare its count with the original.
fn archive(bytes: &[u8]) -> Result<ZipArchive<Cursor<&[u8]>>, ServiceError> {
    if bytes.len() > MAX_BYTES {
        return Err(INVALID_ZIP);
    }
    let pos = bytes
        .windows(22)
        .rposition(|part| part.starts_with(b"PK\x05\x06"))
        .ok_or(INVALID_ZIP)?;
    let end = &bytes[pos..];
    let short = |i: usize| u16::from_le_bytes([end[i], end[i + 1]]) as usize;
    let long = |i: usize| u32::from_le_bytes([end[i], end[i + 1], end[i + 2], end[i + 3]]) as u64;
    let count = short(10);
    if short(4) != 0
        || short(6) != 0
        || short(8) != count
        || count > MAX_ENTRIES
        || short(20) + 22 != end.len()
        || long(12) > 512_000
        || long(16) + long(12) != pos as u64
    {
        return Err(ServiceError::Validation(
            "Use a single ZIP32 package with up to 512 entries",
        ));
    }
    let zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| INVALID_ZIP)?;
    if zip.len() != count
        || zip.offset() != 0
        || zip.central_directory_start() != long(16)
        || zip.zip64_comment().is_some()
    {
        return Err(ServiceError::Validation(
            "Duplicate files or invalid ZIP directory",
        ));
    }
    Ok(zip)
}

fn unpack(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, ServiceError> {
    let mut zip = archive(bytes)?;
    let mut files = BTreeMap::new();
    let mut remaining = MAX_BYTES;
    for index in 0..zip.len() {
        let file = zip.by_index(index).map_err(|_| INVALID_ZIP)?;
        let name = file.name().to_owned();
        let path = name.strip_suffix('/').unwrap_or(&name);
        let kind = file.unix_mode().unwrap_or_default() & 0o170000;
        if file.encrypted()
            || (kind != 0 && kind != if file.is_dir() { 0o040000 } else { 0o100000 })
            || name.len() > 512
            || name.as_bytes() != file.name_raw()
            || !path.split('/').all(|part| {
                !part.is_empty()
                    && !part.starts_with('.')
                    && part
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
            })
        {
            return Err(ServiceError::Validation(
                "Use simple relative paths and regular, unencrypted files",
            ));
        }
        if file.is_dir() {
            if file.size() != 0 || (path != "dist" && !path.starts_with("dist/")) {
                return Err(INVALID_ZIP);
            }
            continue;
        }
        let max = if path == "manifest.json" {
            remaining.min(MANIFEST_LIMIT)
        } else if path.starts_with("dist/") && mime(path).is_some() {
            remaining
        } else {
            return Err(ServiceError::Validation(
                "Unexpected file in extension package",
            ));
        };
        let size = file.size();
        if size > max as u64 {
            return Err(ServiceError::Validation(
                "Manifest exceeds 32 KiB or expanded package exceeds 10 MB",
            ));
        }
        let mut data = Vec::new();
        file.take(size + 1)
            .read_to_end(&mut data)
            .map_err(|_| INVALID_ZIP)?;
        if data.len() as u64 != size {
            return Err(INVALID_ZIP);
        }
        remaining -= data.len();
        files.insert(name, data);
    }
    Ok(files)
}
