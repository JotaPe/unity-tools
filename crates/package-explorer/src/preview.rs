use crate::package::{Asset, Package, cancelled};
use anyhow::{Context, Result, ensure};
use std::{io::Cursor, sync::atomic::AtomicBool};

pub const TEXT_LIMIT: u64 = 2 * 1024 * 1024;
pub const IMAGE_LIMIT: u64 = 128 * 1024 * 1024;

pub struct Raster {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
}

#[derive(Default)]
pub struct Preview {
    pub text: Option<String>,
    pub image: Option<Raster>,
    pub metadata: Option<String>,
    pub notes: Vec<String>,
}

pub fn load(package: &Package, asset: &Asset, cancel: &AtomicBool) -> Result<Preview> {
    let mut preview = Preview::default();
    cancelled(cancel)?;
    if let Some(meta) = asset.meta {
        match package
            .read(meta, TEXT_LIMIT)
            .and_then(|bytes| decode_text(&bytes))
        {
            Ok(text) => preview.metadata = Some(text),
            Err(error) => preview.notes.push(format!("Metadata preview: {error:#}")),
        }
    }
    cancelled(cancel)?;
    if let Some(data) = asset.data {
        let extension = asset.extension();
        if let Some(format) = image_format(&extension) {
            match package
                .read(data, IMAGE_LIMIT)
                .and_then(|bytes| decode_image(&bytes, format))
            {
                Ok(image) => preview.image = Some(image),
                Err(error) => preview.notes.push(format!("Image preview: {error:#}")),
            }
        } else if data.size <= TEXT_LIMIT {
            let bytes = package.read(data, TEXT_LIMIT)?;
            match decode_text(&bytes) {
                Ok(text) => preview.text = Some(text),
                Err(_) => preview
                    .notes
                    .push("This file does not have a text preview.".into()),
            }
        } else {
            preview.notes.push(
                "Text previews are limited to 2 MiB. Extract this file to read it in another app."
                    .into(),
            );
        }
    }
    cancelled(cancel)?;
    if preview.image.is_none()
        && preview.text.is_none()
        && let Some(thumbnail) = asset.preview
    {
        match package
            .read(thumbnail, IMAGE_LIMIT)
            .and_then(|bytes| decode_image(&bytes, image::ImageFormat::Png))
        {
            Ok(image) => {
                preview.image = Some(image);
                preview
                    .notes
                    .push("This is the preview image stored in the package.".into());
            }
            Err(error) => preview
                .notes
                .push(format!("Package image preview: {error:#}")),
        }
    }
    cancelled(cancel)?;
    // Keep editor layout bounded even for minified shaders or one giant YAML line.
    for text in [&mut preview.text, &mut preview.metadata]
        .into_iter()
        .flatten()
    {
        const DISPLAY_BYTES: usize = 32 * 1024;
        if text.len() > DISPLAY_BYTES {
            text.truncate(text.floor_char_boundary(DISPLAY_BYTES));
            text.push_str("\n… [preview truncated]");
        }
    }
    Ok(preview)
}

fn image_format(extension: &str) -> Option<image::ImageFormat> {
    Some(match extension {
        "png" => image::ImageFormat::Png,
        "jpg" | "jpeg" => image::ImageFormat::Jpeg,
        "bmp" => image::ImageFormat::Bmp,
        "tga" => image::ImageFormat::Tga,
        _ => return None,
    })
}

pub fn decode_image(bytes: &[u8], format: image::ImageFormat) -> Result<Raster> {
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(IMAGE_LIMIT);
    reader.limits(limits);
    let image = reader
        .decode()
        .context("Cannot decode this image within the 128 MiB limit.")?;
    let pixels = u64::from(image.width()) * u64::from(image.height());
    ensure!(
        pixels <= IMAGE_LIMIT / 4,
        "The decoded image exceeds 128 MiB."
    );
    Ok(Raster {
        size: [image.width() as usize, image.height() as usize],
        rgba: image.to_rgba8().into_raw(),
    })
}

pub fn decode_text(bytes: &[u8]) -> Result<String> {
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        ensure!(
            bytes.len().is_multiple_of(2),
            "The UTF-16 text ends in an incomplete character."
        );
        let little = bytes[0] == 0xff;
        let words = bytes[2..].as_chunks::<2>().0.iter().map(|pair| {
            if little {
                u16::from_le_bytes([pair[0], pair[1]])
            } else {
                u16::from_be_bytes([pair[0], pair[1]])
            }
        });
        return String::from_utf16(&words.collect::<Vec<_>>())
            .context("The file contains invalid UTF-16 text.");
    }
    ensure!(
        !bytes
            .iter()
            .any(|&byte| byte == 0 || byte < 9 || (14..32).contains(&byte)),
        "The file contains binary data."
    );
    Ok(std::str::from_utf8(bytes)
        .context("The file is not UTF-8 text.")?
        .trim_start_matches('\u{feff}')
        .to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_utf8_and_both_utf16_byte_orders() {
        assert_eq!(decode_text("Ol\u{e1}".as_bytes()).unwrap(), "Ol\u{e1}");
        assert_eq!(decode_text(&[255, 254, 65, 0]).unwrap(), "A");
        assert_eq!(decode_text(&[254, 255, 0, 65]).unwrap(), "A");
        assert!(decode_text(&[255, 254, 65]).is_err());
        assert!(decode_text(b"binary\0data").is_err());
    }

    #[test]
    fn decodes_pixels_and_rejects_a_broken_image() {
        let source = image::RgbaImage::from_pixel(2, 3, image::Rgba([17, 90, 200, 128]));
        let mut bytes = Cursor::new(Vec::new());
        source
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        let decoded = decode_image(bytes.get_ref(), image::ImageFormat::Png).unwrap();
        assert_eq!(decoded.size, [2, 3]);
        assert_eq!(&decoded.rgba[..4], &[17, 90, 200, 128]);
        assert!(decode_image(b"not png", image::ImageFormat::Png).is_err());
    }
}
