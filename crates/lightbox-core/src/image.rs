//! What lightbox reads of an image file: whether its name is an image's,
//! and its width and height from its header. The formats' headers are
//! small, so they are read here, where Flux checks them, rather than by a
//! decoder it cannot (`agent-cli help crates`).

/// Whether a file named `name` is an image lightbox takes, by its
/// extension, in any case: png, jpg, jpeg, webp, gif.
pub fn is_image(name: &str) -> bool {
    let Some((_, extension)) = name.rsplit_once('.') else {
        return false;
    };
    let extension = extension.to_ascii_lowercase();
    matches!(extension.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif")
}

/// The upright width and height an image's header says, a PNG's, a JPEG's,
/// a WebP's or a GIF's: each at least one pixel; none for anything else,
/// a zero dimension, or a header cut short.
#[flux_rs::sig(fn(&[u8]) -> Option<(u32{w: 1 <= w}, u32{h: 1 <= h})>)]
pub fn dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let (width, height) = match format(bytes)? {
        Format::Png => png(bytes)?,
        Format::Gif => (le16(bytes, 6)?, le16(bytes, 8)?),
        Format::Jpeg => jpeg(bytes.get(2..)?)?,
        Format::Webp => webp(bytes)?,
    };
    if width == 0 || height == 0 {
        return None;
    }
    Some((width, height))
}

/// A PNG's size, from its first chunk, `IHDR`: its width and height,
/// big-endian.
fn png(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    Some((be32(bytes, 16)?, be32(bytes, 20)?))
}

/// The formats lightbox reads.
enum Format {
    Png,
    Gif,
    Jpeg,
    Webp,
}

/// The format an image's header says; none for anything else.
fn format(bytes: &[u8]) -> Option<Format> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(Format::Png)
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some(Format::Gif)
    } else if bytes.starts_with(b"\xff\xd8") {
        Some(Format::Jpeg)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12)? == b"WEBP" {
        Some(Format::Webp)
    } else {
        None
    }
}

/// A WebP's size, by its first chunk: lossy (`VP8 `), lossless (`VP8L`)
/// or extended (`VP8X`).
fn webp(bytes: &[u8]) -> Option<(u32, u32)> {
    match bytes.get(12..16)? {
        b"VP8 " => Some((le16(bytes, 26)? & 0x3fff, le16(bytes, 28)? & 0x3fff)),
        b"VP8L" => {
            // 14 bits of width less one, then 14 of height less one.
            let bits = le32(bytes, 21)?;
            let width = (bits & 0x3fff).checked_add(1)?;
            let height = ((bits >> 14) & 0x3fff).checked_add(1)?;
            Some((width, height))
        }
        // 24 bits each, less one: Flux proves the one added fits.
        b"VP8X" => Some((le24(bytes, 24)? + 1, le24(bytes, 27)? + 1)),
        _ => None,
    }
}

/// A JPEG's upright size, from its first frame header (SOF) and any EXIF
/// APP1 orientation before it, `segments` its bytes after its start marker:
/// each segment a marker, then a length that counts itself, then the rest.
fn jpeg(segments: &[u8]) -> Option<(u32, u32)> {
    let mut swapped = false;
    let mut seen_exif = false;
    let mut rest = segments;
    loop {
        let (&mark, after) = rest.split_first()?;
        if mark != 0xff {
            return None;
        }
        let (&marker, segment) = after.split_first()?;
        match marker {
            // A fill byte before a marker.
            0xff => rest = after,
            // A marker that stands alone, without a length.
            0x01 | 0xd0..=0xd8 => rest = segment,
            // A frame header: its length, its precision, then its height
            // and its width.
            0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                let (width, height) = (be16(segment, 5)?, be16(segment, 3)?);
                return Some(if swapped {
                    (height, width)
                } else {
                    (width, height)
                });
            }
            _ => {
                let length = usize::try_from(be16(segment, 0)?).ok()?;
                if length < 2 {
                    return None;
                }
                if marker == 0xe1
                    && !seen_exif
                    && let Some(tiff) = segment.get(2..length)?.strip_prefix(b"Exif\0\0")
                {
                    seen_exif = true;
                    swapped = exif_swaps(tiff).unwrap_or(false);
                }
                rest = segment.get(length..)?;
            }
        }
    }
}

/// Whether the TIFF header `tiff` inside an EXIF APP1 segment carries an
/// orientation (tag `0x0112`) that swaps width and height: orientations 5
/// through 8 (90° or 270° rotation, with or without reflection).
fn exif_swaps(tiff: &[u8]) -> Option<bool> {
    let little = match tiff.get(0..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    if u16_at(tiff, 2, little)? != 42 {
        return None;
    }
    let offset = usize::try_from(u32_at(tiff, 4, little)?).ok()?;
    let ifd = tiff.get(offset..)?;
    let count = usize::try_from(u16_at(ifd, 0, little)?).ok()?;
    let mut rest = ifd.get(2..)?;
    for _ in 0..count {
        let entry = rest.get(..12)?;
        if u16_at(entry, 0, little)? == 0x0112
            && u16_at(entry, 2, little)? == 3
            && u32_at(entry, 4, little)? == 1
        {
            let orientation = u16_at(entry, 8, little)?;
            return Some(matches!(orientation, 5..=8));
        }
        rest = rest.get(12..)?;
    }
    None
}

/// The two bytes of `bytes` at `at`, little-endian when `little`, else
/// big-endian.
fn u16_at(bytes: &[u8], at: usize, little: bool) -> Option<u32> {
    if little {
        le16(bytes, at)
    } else {
        be16(bytes, at)
    }
}

/// The four bytes of `bytes` at `at`, little-endian when `little`, else
/// big-endian.
fn u32_at(bytes: &[u8], at: usize, little: bool) -> Option<u32> {
    if little {
        le32(bytes, at)
    } else {
        be32(bytes, at)
    }
}

/// The two bytes of `bytes` at `at`, big-endian: at most 16 bits.
#[flux_rs::sig(fn(&[u8], usize) -> Option<u32{v: v <= 65535}>)]
fn be16(bytes: &[u8], at: usize) -> Option<u32> {
    let rest = bytes.get(at..)?;
    let [hi, lo] = [*rest.first()?, *rest.get(1)?];
    Some(hi as u32 * 256 + lo as u32)
}

/// The four bytes of `bytes` at `at`.
fn four(bytes: &[u8], at: usize) -> Option<[u8; 4]> {
    let rest = bytes.get(at..)?;
    Some([*rest.first()?, *rest.get(1)?, *rest.get(2)?, *rest.get(3)?])
}

/// The four bytes of `bytes` at `at`, big-endian.
fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(four(bytes, at)?))
}

/// The two bytes of `bytes` at `at`, little-endian: at most 16 bits.
#[flux_rs::sig(fn(&[u8], usize) -> Option<u32{v: v <= 65535}>)]
fn le16(bytes: &[u8], at: usize) -> Option<u32> {
    let rest = bytes.get(at..)?;
    let [lo, hi] = [*rest.first()?, *rest.get(1)?];
    Some(hi as u32 * 256 + lo as u32)
}

/// The three bytes of `bytes` at `at`, little-endian: at most 24 bits.
#[flux_rs::sig(fn(&[u8], usize) -> Option<u32{v: v < 16777216}>)]
fn le24(bytes: &[u8], at: usize) -> Option<u32> {
    let rest = bytes.get(at..)?;
    let [a, b, c] = [*rest.first()?, *rest.get(1)?, *rest.get(2)?];
    Some((c as u32 * 256 + b as u32) * 256 + a as u32)
}

/// The four bytes of `bytes` at `at`, little-endian.
fn le32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(four(bytes, at)?))
}

/// The media type an image's header says, as a server sends it: a PNG's, a
/// JPEG's, a WebP's or a GIF's; none for anything else.
pub fn media_type(bytes: &[u8]) -> Option<&'static str> {
    Some(match format(bytes)? {
        Format::Png => "image/png",
        Format::Gif => "image/gif",
        Format::Jpeg => "image/jpeg",
        Format::Webp => "image/webp",
    })
}
