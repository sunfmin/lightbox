//! How far a picture agrees with the person (ADR 0026), worked out from how
//! often they looked at it and what they said of it; and what a look is.

use crate::changed::Look;

/// How long, in seconds, a picture is open large in a window in front before
/// it was looked at.
pub const LOOK: u64 = 2;

/// How long, in seconds, after a look at an image was counted another is the
/// same one: it is not counted.
pub const SAME_LOOK: i64 = 30 * 60;

/// The looks at image `image` once version `version`, by its id, is looked at
/// at `at`, in seconds since the epoch, where they were `before`, none for
/// its first: counted unless one counted was within [`SAME_LOOK`], the
/// version the one last looked at either way.
pub fn looked(before: Option<&Look>, image: i64, version: i64, at: i64) -> Look {
    let Some(before) = before else {
        return Look {
            image,
            count: 1,
            version,
            counted_at: at,
            looked_at: at,
        };
    };
    let counts = at.saturating_sub(before.counted_at) > SAME_LOOK;
    Look {
        image,
        count: before.count.saturating_add(u32::from(counts)),
        version,
        counted_at: if counts { at } else { before.counted_at },
        looked_at: at.max(before.looked_at),
    }
}

/// `look`'s answer: the image, how many looks at it are counted, and the
/// version last looked at.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Looked {
    pub image: i64,
    pub looks: u32,
    pub version: i64,
}
