//! A picture scaled down for a page's thumbnail: the widths `serve` scales
//! to, which of them is enough where a page shows it, and its size there.

/// The widths, in pixels, a picture is scaled down to: a fixed few, so
/// what is derived of a picture is bounded.
pub const WIDTHS: [u32; 4] = [280, 560, 832, 1120];

/// [`WIDTHS`] as text, `between` each two.
pub fn widths(between: &str) -> String {
    let mut text = String::new();
    for width in WIDTHS {
        if !text.is_empty() {
            text.push_str(between);
        }
        text.push_str(&width.to_string());
    }
    text
}

/// The pixels to a CSS pixel a thumbnail is sharp at.
const SHARP: u64 = 2;

/// One of [`WIDTHS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Width(u32);

impl Width {
    /// The width a path asks for as `text`; none outside [`WIDTHS`].
    pub fn asked(text: &str) -> Option<Width> {
        let asked: u32 = text.parse().ok()?;
        WIDTHS.contains(&asked).then_some(Width(asked))
    }

    /// The least width that keeps a picture `width` by `height` sharp
    /// fitted in a box `across` by `down` CSS pixels; none when only the
    /// whole picture does, or it is no wider.
    pub fn enough((width, height): (u32, u32), (across, down): (u32, u32)) -> Option<Width> {
        let across = u64::from(across).checked_mul(SHARP)?;
        let down = u64::from(down).checked_mul(SHARP)?;
        for one in WIDTHS {
            // As tall as the box at this width, it is no wider in it.
            let tall = u64::from(one).checked_mul(u64::from(height))?;
            let fills = tall >= down.checked_mul(u64::from(width))?;
            if one < width && (u64::from(one) >= across || fills) {
                return Some(Width(one));
            }
        }
        None
    }

    /// Its pixels.
    pub fn pixels(self) -> u32 {
        self.0
    }

    /// The size of a picture `width` by `height` scaled down to it, its
    /// ratio kept; none for one no wider, which is never enlarged.
    pub fn scaled(self, (width, height): (u32, u32)) -> Option<(u32, u32)> {
        if width <= self.0 {
            return None;
        }
        let whole = u64::from(width);
        let scaled = u64::from(height).checked_mul(u64::from(self.0))?;
        let down = scaled.checked_add(whole / 2)?.checked_div(whole)?;
        Some((self.0, u32::try_from(down).ok()?.max(1)))
    }
}
