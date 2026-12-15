use super::{Asset, Error, invalid};
use image::{ImageFormat, ImageReader, Limits};
use std::{collections::BTreeMap, io::Cursor};

pub fn validate(files: BTreeMap<String, Vec<u8>>) -> Result<BTreeMap<String, Asset>, Error> {
    let mut assets = BTreeMap::new();
    let mut pixels = 40_000_000;
    for (name, bytes) in files {
        let mime = match name
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "png" => image(&name, &bytes, ImageFormat::Png, &mut pixels)?,
            "webp" => image(&name, &bytes, ImageFormat::WebP, &mut pixels)?,
            "jpg" | "jpeg" => image(&name, &bytes, ImageFormat::Jpeg, &mut pixels)?,
            "woff2" if woff2(&bytes) => "font/woff2",
            _ => {
                return Err(invalid(format!(
                    "Invalid or unsupported asset {name}. Use PNG, JPEG, WebP or WOFF2"
                )));
            }
        };
        assets.insert(name, Asset { mime, bytes });
    }
    Ok(assets)
}

fn image(
    name: &str,
    data: &[u8],
    format: ImageFormat,
    remaining: &mut u64,
) -> Result<&'static str, Error> {
    let error = || invalid(format!("Invalid or oversized image {name}"));
    let reader = || ImageReader::with_format(Cursor::new(data), format);
    let (width, height) = reader().into_dimensions().map_err(|_| error())?;
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 || pixels > (*remaining).min(16_000_000) {
        return Err(error());
    }
    *remaining -= pixels;
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96_000_000);
    let mut decoder = reader();
    decoder.limits(limits);
    decoder.decode().map_err(|_| error())?;
    Ok(format.to_mime_type())
}

// Check the WOFF2 header and declared expansion before serving font bytes.
fn woff2(data: &[u8]) -> bool {
    if data.len() <= 48 || !data.starts_with(b"wOF2") {
        return false;
    }
    let word =
        |n: usize| u32::from_be_bytes([data[n], data[n + 1], data[n + 2], data[n + 3]]) as usize;
    matches!(word(4), 0x00010000 | 0x4f54544f)
        && word(8) == data.len()
        && (1..=256).contains(&u16::from_be_bytes([data[12], data[13]]))
        && data[14..16] == [0, 0]
        && (12..=16_000_000).contains(&word(16))
        && (1..data.len() - 48).contains(&word(20))
}
