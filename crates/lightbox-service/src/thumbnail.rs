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

    #[test]
    fn dimensions_matches_decoded_for_every_jpeg_exif_orientation() {
        let img = RgbImage::from_pixel(60, 40, Rgb([100, 150, 200]));
        let mut raw = Cursor::new(Vec::new());
        img.write_to(&mut raw, ImageFormat::Jpeg).unwrap();
        let raw = raw.into_inner();
        for o in 1u8..=8 {
            let le = [
                0xff, 0xe1, 0x00, 0x1e, b'E', b'x', b'i', b'f', 0, 0, b'I', b'I', 42, 0, 8, 0, 0,
                0, 1, 0, 0x12, 0x01, 3, 0, 1, 0, 0, 0, o, 0, 0, 0,
            ];
            let be = [
                0xff, 0xe1, 0x00, 0x1e, b'E', b'x', b'i', b'f', 0, 0, b'M', b'M', 0, 42, 0, 0, 0,
                8, 0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, o, 0, 0,
            ];
            for app1 in [le, be] {
                let bytes = [&raw[..2], &app1[..], &raw[2..]].concat();
                let (picture, _) = decoded(&bytes).unwrap();
                assert_eq!(
                    lightbox_core::dimensions(&bytes),
                    Some(picture.dimensions())
                );
            }
        }
    }
}
