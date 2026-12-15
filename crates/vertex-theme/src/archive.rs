use super::{Error, MAX_PACKAGE_BYTES, Theme, invalid};
use std::{
    collections::BTreeMap,
    io::{Cursor, Read, Write},
};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

pub const MAX_EXPANDED: u64 = 20_000_000;
pub const MAX_ENTRIES: usize = 128;

/// Return an archive only if the exact bytes pass the normal importer.
pub fn build(files: BTreeMap<String, impl AsRef<[u8]>>) -> Result<Vec<u8>, Error> {
    if files.len() > MAX_ENTRIES {
        return Err(invalid("A theme can contain up to 128 entries"));
    }

    let mut remaining = MAX_EXPANDED;
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (path, data) in files {
        let bytes = data.as_ref();
        if path.len() > 200 || path.ends_with('/') || bytes.len() as u64 > remaining {
            return Err(invalid(
                "Invalid theme path or package exceeds 20 MB unpacked",
            ));
        }
        remaining -= bytes.len() as u64;
        writer
            .start_file(path, options)
            .map_err(|_| invalid("Invalid theme path"))?;
        writer
            .write_all(bytes)
            .map_err(|_| invalid("Cannot write theme file"))?;
    }
    let package = writer
        .finish()
        .map_err(|_| invalid("Cannot finish theme package"))?
        .into_inner();
    Theme::read(&package)?;
    Ok(package)
}

// Check the ZIP32 directory before allocating per-entry state. ZIP readers
// may coalesce duplicate names, so compare the count after parsing too.
fn directory(bytes: &[u8]) -> Result<(usize, u64), Error> {
    if bytes.len() as u64 > MAX_PACKAGE_BYTES || bytes.len() < 22 {
        return Err(invalid("Expected a .vpt ZIP package up to 10 MB"));
    }
    let tail = &bytes[bytes.len().saturating_sub(65535 + 22)..];
    let position = tail
        .windows(22)
        .rposition(|w| w.starts_with(b"PK\x05\x06"))
        .ok_or_else(|| invalid("Missing ZIP directory"))?;
    let end = &tail[position..];
    let short = |n: usize| u16::from_le_bytes([end[n], end[n + 1]]) as usize;
    let long = |n: usize| u32::from_le_bytes([end[n], end[n + 1], end[n + 2], end[n + 3]]) as u64;
    let count = short(10);
    if short(4) != 0
        || short(6) != 0
        || short(8) != count
        || count > MAX_ENTRIES
        || short(20) + 22 != end.len()
        || long(12) > 256_000
        || long(16) + long(12) + end.len() as u64 != bytes.len() as u64
    {
        return Err(invalid("Use one ZIP32 archive with at most 128 entries"));
    }
    Ok((count, long(16)))
}

pub fn read(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, Error> {
    let (count, offset) = directory(bytes)?;
    let mut zip =
        ZipArchive::new(Cursor::new(bytes)).map_err(|_| invalid("Invalid ZIP archive"))?;
    if zip.len() != count
        || zip.offset() != 0
        || zip.central_directory_start() != offset
        || zip.zip64_comment().is_some()
    {
        return Err(invalid("Duplicate files or invalid ZIP directory"));
    }

    let mut files = BTreeMap::new();
    let mut remaining = MAX_EXPANDED;
    for index in 0..count {
        let file = zip
            .by_index(index)
            .map_err(|_| invalid("Cannot open ZIP entry"))?;
        let is_dir = file.is_dir();
        let kind = file.unix_mode().unwrap_or_default() & 0o170000;
        if file.encrypted() || (kind != 0 && kind != if is_dir { 0o040000 } else { 0o100000 }) {
            return Err(invalid("Only regular, unencrypted files are allowed"));
        }

        let name = file.name().to_owned();
        let path = name.strip_suffix('/').unwrap_or(&name);
        if name.len() > 200
            || name.as_bytes() != file.name_raw()
            || !path.split('/').all(|segment| {
                !segment.is_empty()
                    && !segment.starts_with('.')
                    && segment
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
            })
        {
            return Err(invalid(
                "Use simple relative filenames without spaces or hidden files",
            ));
        }
        if is_dir {
            if (path != "assets" && !path.starts_with("assets/")) || file.size() != 0 {
                return Err(invalid("Only directories under assets/ are allowed"));
            }
            continue;
        }

        let limit = match path {
            "manifest.json" => 8_192,
            "theme.css" => 512_000,
            "preview.png" => 2_000_000,
            _ if path.starts_with("assets/") => 5_000_000,
            _ => return Err(invalid(format!("Unexpected file {path}"))),
        };
        let size = file.size();
        if size == 0 || size > remaining.min(limit) {
            return Err(invalid(format!(
                "{path} is empty or exceeds the size limit"
            )));
        }
        let mut data = Vec::new();
        file.take(size + 1)
            .read_to_end(&mut data)
            .map_err(|_| invalid(format!("Corrupt file {path}")))?;
        if data.len() as u64 != size {
            return Err(invalid("Incorrect ZIP entry size"));
        }
        remaining -= size;
        files.insert(name, data);
    }
    Ok(files)
}
