//! A picture scaled down for a page's thumbnail: the widths `serve` scales
//! to, and its size there.

/// The widths, in pixels, a picture is scaled down to: a fixed few, so
/// what is derived of a picture is bounded.
pub const WIDTHS: [u32; 4] = [280, 560, 832, 1120];

/// [`WIDTHS`] as text, `between` each two.
pub fn widths(between: &str) -> String {
    let widths: Vec<String> = WIDTHS.iter().map(u32::to_string).collect();
    widths.join(between)
}

/// One of [`WIDTHS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Width(u32);

impl Width {
    /// The width a path asks for as `text`; none outside [`WIDTHS`].
    pub fn asked(text: &str) -> Option<Width> {
        let asked: u32 = text.parse().ok()?;
        WIDTHS.contains(&asked).then_some(Width(asked))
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
