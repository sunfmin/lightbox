//! A version's picture scaled down to a width, for the desk's thumbnails:
//! drawn from its blob when first asked for and kept in `thumbnails/`
//! beside the store, a cache: deleted, it is drawn again.

use std::io::Cursor;

use agent_cli_runtime::Refusal;
use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageEncoder, ImageReader, ImageResult};
use lightbox_core::thumbnail::Width;

use crate::{Process, beside, browse, stored};

/// The picture of the blob `sha256`, scaled down to `width`; whole when it
/// is no wider, or cannot be decoded; none when no version names it.
pub fn thumbnail(
    process: &Process,
    sha256: &str,
    width: Width,
) -> Result<Option<Vec<u8>>, Refusal> {
    let Some(blob) = browse::blob_file(process, sha256)? else {
        return Ok(None);
    };
    let cache = beside(process, "thumbnails")?;
    let name = format!("{sha256}-{}", width.pixels());
    if let Ok(kept) = std::fs::read(cache.join(&name)) {
        return Ok(Some(kept));
    }
    let whole = browse::bytes(&blob)?;
    let Ok(Some(scaled)) = drawn(&whole, width) else {
        return Ok(Some(whole));
    };
    // Not kept (a full disk), it is drawn again when next asked for.
    let _ = stored(&cache, &name, &scaled);
    Ok(Some(scaled))
}

/// The picture `bytes` hold, its first frame, upright, scaled down to
/// `width` as a PNG of 8 bits a channel in its own colour space; none when
/// it is no wider.
fn drawn(bytes: &[u8], width: Width) -> ImageResult<Option<Vec<u8>>> {
    let (picture, colours) = decoded(bytes)?;
    let Some((across, down)) = width.scaled((picture.width(), picture.height())) else {
        return Ok(None);
    };
    let picture = match picture.color().has_alpha() {
        true => DynamicImage::ImageRgba8(picture.into_rgba8()),
        false => DynamicImage::ImageRgb8(picture.into_rgb8()),
    };
    let scaled = picture.resize_exact(across, down, FilterType::CatmullRom);
    let mut png = Vec::new();
    let mut encoder = PngEncoder::new(&mut png);
    if let Some(colours) = colours {
        // A PNG holds any profile.
        let _ = encoder.set_icc_profile(colours);
    }
    scaled.write_with_encoder(encoder)?;
    Ok(Some(png))
}

/// The picture `bytes` hold, its first frame, upright as a browser shows
/// it, and its colour profile, if it has one.
pub(crate) fn decoded(bytes: &[u8]) -> ImageResult<(DynamicImage, Option<Vec<u8>>)> {
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut decoder = reader.into_decoder()?;
    let (colours, upright) = (decoder.icc_profile()?, decoder.orientation()?);
    let mut picture = DynamicImage::from_decoder(decoder)?;
    picture.apply_orientation(upright);
    Ok((picture, colours))
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use image::{GenericImageView, ImageFormat, Rgb, RgbImage};

    use super::decoded;

    fn jpeg_with_exif(width: u32, height: u32, little: bool, orientation: u16) -> Vec<u8> {
        let img = RgbImage::from_pixel(width, height, Rgb([100, 150, 200]));
        let mut raw = Cursor::new(Vec::new());
        img.write_to(&mut raw, ImageFormat::Jpeg).unwrap();
        let raw = raw.into_inner();
        let u16_b = |v: u16| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let u32_b = |v: u32| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let mut payload = b"Exif\0\0".to_vec();
        payload.extend_from_slice(if little { b"II" } else { b"MM" });
        payload.extend_from_slice(&u16_b(42));
        payload.extend_from_slice(&u32_b(8));
        payload.extend_from_slice(&u16_b(1));
        payload.extend_from_slice(&u16_b(0x0112));
        payload.extend_from_slice(&u16_b(3));
        payload.extend_from_slice(&u32_b(1));
        payload.extend_from_slice(&u16_b(orientation));
        payload.extend_from_slice(&[0, 0]);
        let len = u16::try_from(payload.len() + 2).unwrap();
        let mut out = raw[..2].to_vec();
        out.extend_from_slice(&[0xff, 0xe1]);
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&payload);
        out.extend_from_slice(&raw[2..]);
        out
    }

    #[test]
    fn dimensions_matches_decoded_for_every_jpeg_exif_orientation() {
        for little in [true, false] {
            for orientation in 1u16..=8 {
                let bytes = jpeg_with_exif(60, 40, little, orientation);
                let (picture, _) = decoded(&bytes).unwrap();
                assert_eq!(
                    lightbox_core::dimensions(&bytes),
                    Some(picture.dimensions()),
                    "little={little} orientation={orientation}"
                );
            }
        }
    }
}
