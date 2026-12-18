//! How much a version's picture differs from its baseline's, and where
//! (ADR 0020): the pixels an eye can find different and the box that holds
//! them, or that its size changed. A picture no pixel of which differs
//! visibly makes no version (ADR 0034).

use serde::{Deserialize, Serialize};

/// A pixel differs visibly when one of its channels differs by more than
/// this, of 255: below it no eye finds it.
pub const VISIBLE: u8 = 24;

/// A version's picture against its baseline's, under `"difference"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Difference {
    /// The two are of another size: their pixels are not compared.
    Resized,
    /// No pixel differs visibly.
    Unseen,
    /// `pixels` of the version's differ visibly, every one within `area`.
    Seen { pixels: u64, area: Area },
}

/// A box on a picture, in its pixels from its top left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Area {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// A picture decoded: its size and its pixels, row by row, four bytes
/// each, red, green, blue and alpha.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pixels {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Pixels {
    /// The picture `width` by `height` whose pixels `rgba` holds.
    pub fn new((width, height): (u32, u32), rgba: Vec<u8>) -> Self {
        Pixels {
            width,
            height,
            rgba,
        }
    }
}

/// How `after` differs from `before`.
pub fn measure(before: &Pixels, after: &Pixels) -> Difference {
    if (before.width, before.height) != (after.width, after.height) {
        return Difference::Resized;
    }
    let width = u64::from(after.width);
    let pairs = (before.rgba.as_chunks::<4>().0.iter()).zip(after.rgba.as_chunks::<4>().0);
    // How many differ, and the first and last column and row that do.
    let mut found: Option<(u64, (u64, u64, u64, u64))> = None;
    let mut at: u64 = 0;
    for (old, new) in pairs {
        let place = (at.checked_rem(width), at.checked_div(width));
        at = at.saturating_add(1);
        let (true, (Some(x), Some(y))) = (visible(old, new), place) else {
            continue;
        };
        found = Some(match found {
            None => (1, (x, y, x, y)),
            Some((pixels, (left, top, right, bottom))) => (
                pixels.saturating_add(1),
                (left.min(x), top.min(y), right.max(x), bottom.max(y)),
            ),
        });
    }
    match found.and_then(|(pixels, bounds)| Some((pixels, area(bounds)?))) {
        Some((pixels, area)) => Difference::Seen { pixels, area },
        None => Difference::Unseen,
    }
}

/// Whether one channel of `old` and `new` differs by more than
/// [`VISIBLE`].
fn visible(old: &[u8; 4], new: &[u8; 4]) -> bool {
    old.iter()
        .zip(new)
        .any(|(old, new)| old.abs_diff(*new) > VISIBLE)
}

/// The box from column `left` and row `top` to `right` and `bottom`, each
/// within it.
fn area((left, top, right, bottom): (u64, u64, u64, u64)) -> Option<Area> {
    let across = right.checked_sub(left)?.checked_add(1)?;
    let down = bottom.checked_sub(top)?.checked_add(1)?;
    Some(Area {
        x: u32::try_from(left).ok()?,
        y: u32::try_from(top).ok()?,
        width: u32::try_from(across).ok()?,
        height: u32::try_from(down).ok()?,
    })
}

impl Difference {
    /// What the desk says of it, on a version `width` by `height`: "2.8%
    /// changed", "Changed size", "No visible change".
    pub fn said(self, (width, height): (u32, u32)) -> String {
        let pixels = match self {
            Difference::Resized => return String::from("Changed size"),
            Difference::Unseen => return String::from("No visible change"),
            Difference::Seen { pixels, .. } => pixels,
        };
        let whole = u64::from(width).saturating_mul(u64::from(height));
        // Tenths of a percent, rounded down: a share is never said larger.
        let tenths = pixels.saturating_mul(1000).checked_div(whole).unwrap_or(0);
        match tenths {
            0 => String::from("Under 0.1% changed"),
            1..100 => format!("{}.{}% changed", tenths / 10, tenths % 10),
            _ => format!("{}% changed", tenths / 10),
        }
    }

    /// The box the desk outlines on a version `width` by `height`: none
    /// when nothing differs visibly, or it covers most of the picture.
    pub fn outline(self, (width, height): (u32, u32)) -> Option<Area> {
        let Difference::Seen { area, .. } = self else {
            return None;
        };
        let boxed = u64::from(area.width).saturating_mul(u64::from(area.height));
        let whole = u64::from(width).saturating_mul(u64::from(height));
        (boxed.saturating_mul(2) <= whole).then_some(area)
    }
}
