//! How far a picture agrees with the person (ADR 0026), worked out from how
//! often they looked at it and what they said of it; and what a look is.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::changed::Look;
use crate::deleted::under;
use crate::difference::Difference;
use crate::view::{Compared, Remarked, Version};

/// How long, in seconds, a picture is open large in a window in front before
/// it was looked at.
pub const LOOK: u64 = 2;

/// How long, in seconds, after a look at an image was counted another is the
/// same one: it is not counted.
pub const SAME_LOOK: i64 = 30 * 60;

/// From how many looks, since the last remark on it was done, a picture that
/// did not change is aligned.
pub const ALIGNED: u32 = 3;

/// How far a picture agrees with the person.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// Not looked at; or, with [`Mark::Acted`], not since.
    #[default]
    Never,
    /// Looked at, too few times to be aligned, or changed since.
    Looked,
    /// Looked at [`ALIGNED`] times with nothing left to say of it.
    Aligned,
    /// A remark on it is not done, or its change has not landed.
    Commented,
}

/// What a picture asks to be looked at again for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    /// Every remark on it was acted on, and it was not looked at since.
    Acted,
    /// It differs visibly from the version last looked at.
    Changed,
}

/// Each level and mark, by its name in a view, and its words on the pages.
pub const SAID: [(&str, &str); 6] = [
    ("never", "Never looked at"),
    ("looked", "Looked at"),
    ("aligned", "Aligned"),
    ("commented", "Commented"),
    ("acted", "Your comment was acted on"),
    ("changed", "Changed since you looked"),
];

/// A picture's alignment: worked out by [`aligned`], never stored. A view
/// leaves out what is none of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alignment {
    pub level: Level,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<Mark>,
    /// How many looks at it are counted, and how many comments were made.
    #[serde(default, skip_serializing_if = "none")]
    pub looks: u32,
    #[serde(default, skip_serializing_if = "none")]
    pub comments: u32,
    /// Whether it would be aligned, had it not changed.
    #[serde(skip)]
    pub lapsed: bool,
}

/// Whether `count` is none, left out of a view.
fn none(count: &u32) -> bool {
    *count == 0
}

/// Where a card lies in the desk's list, by its pictures
/// ([`crate::desk::group`]), the first first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Acted,
    Changed,
    Never,
    Looked,
    #[default]
    Aligned,
}

impl Group {
    pub const ALL: [Group; 5] = [
        Group::Acted,
        Group::Changed,
        Group::Never,
        Group::Looked,
        Group::Aligned,
    ];

    /// The dot it is headed by, and its name in the list.
    pub fn said(self) -> (&'static str, &'static str) {
        match self {
            Group::Acted => ("acted", "Your comments, acted on"),
            Group::Changed => ("changed", "Changed since you looked"),
            Group::Never => ("never", "Never looked at"),
            Group::Looked => ("looked", "Looked at"),
            Group::Aligned => ("aligned", "Aligned"),
        }
    }
}

/// What the person said of a picture: a comment, else a `needs_change` with
/// none; and how it was done, none while it is not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Remark {
    pub comment: bool,
    pub done: Option<Done>,
}

/// A remark done: when, in seconds since the epoch, how many looks at the
/// picture were counted then, and whether what was drawn of it by then has
/// landed (ADR 0015).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Done {
    pub at: i64,
    pub looks: u32,
    pub landed: bool,
}

/// The alignment of a picture looked at as `look` says, none for never, of
/// which `remarks` were made, `changed` when it differs visibly from the
/// version last looked at.
pub fn aligned(look: Option<&Look>, remarks: &[Remark], changed: bool) -> Alignment {
    let (mut comments, mut open) = (0u32, false);
    // The last of them done: when, and the looks counted then.
    let mut done: Option<(i64, u32)> = None;
    for remark in remarks {
        comments = comments.saturating_add(u32::from(remark.comment));
        match remark.done {
            Some(Done { at, looks, landed }) => {
                open |= !landed;
                let (last, counted) = done.unwrap_or((at, looks));
                done = Some((last.max(at), counted.max(looks)));
            }
            None => open = true,
        }
    }
    let looks = look.map_or(0, |look| look.count);
    let since = match done {
        Some((at, counted)) => since(look, at, counted),
        None => looks,
    };
    let changed = changed && look.is_some();
    Alignment {
        level: match since {
            _ if open => Level::Commented,
            0 => Level::Never,
            ALIGNED.. if !changed => Level::Aligned,
            _ => Level::Looked,
        },
        mark: if !open && since == 0 && done.is_some() {
            Some(Mark::Acted)
        } else {
            changed.then_some(Mark::Changed)
        },
        looks,
        comments,
        lapsed: !open && changed && since >= ALIGNED,
    }
}

/// How many looks there were since `at`, when `counted` were counted. One not
/// counted, so soon after another, was a look all the same.
pub fn since(look: Option<&Look>, at: i64, counted: u32) -> u32 {
    let Some(look) = look else { return 0 };
    let more = look.count.saturating_sub(counted);
    more.max(u32::from(look.looked_at > at))
}

/// The version `version` is compared with, by its number: the one last
/// `looked` at; with none, or when that is this one, the one before it, which
/// its batch was measured against.
pub fn against(version: &Version, looked: Option<i64>) -> Option<i64> {
    match looked {
        Some(seq) if seq != version.seq => looked,
        _ => version.previous,
    }
}

/// Whether an eye finds `compared`'s version different from its baseline
/// (ADR 0020): another size is, and one not measured yet counts as it.
pub fn differs(compared: &Compared) -> bool {
    let Some(baseline) = &compared.baseline else {
        return false;
    };
    baseline.sha256 != compared.version.sha256 && compared.difference != Some(Difference::Unseen)
}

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

/// What `alignment` asks (ADR 0027): the pictures of a project, narrowed to
/// what each of the others names, if any.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Asked {
    /// The project, as `add` answers it.
    pub project: String,
    /// Pictures, or directories of them, from the repo's root; none for all.
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub screen: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
}

impl Asked {
    /// Whether it asks for the picture at `path`, which shows the screen and
    /// state `shows`, none when no manifest named it.
    pub fn holds(&self, path: &str, shows: Option<&(String, String)>) -> bool {
        let named = |asked: &Option<String>, shown: Option<&String>| {
            asked.is_none() || asked.as_ref() == shown
        };
        let given = |given: &String| under(path, given.trim_end_matches('/'));
        (self.paths.is_empty() || self.paths.iter().any(given))
            && named(&self.screen, shows.map(|(screen, _)| screen))
            && named(&self.state, shows.map(|(_, state)| state))
    }
}

/// `alignment`'s answer: the project, and each picture asked for, by screen,
/// state and variant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Pictures {
    pub project: String,
    pub pictures: Vec<Standing>,
}

/// How one picture stands with the person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Standing {
    pub path: String,
    /// What it shows, none when no manifest named it.
    pub screen: Option<String>,
    pub state: Option<String>,
    pub variant: BTreeMap<String, String>,
    /// The version it stands at, by its number: the latest landed.
    pub version: i64,
    pub alignment: Level,
    /// How many looks at it are counted.
    pub looks: u32,
    /// Whether it differs visibly from the version last looked at.
    pub changed: bool,
    /// What was said of it, the latest first.
    pub comments: Vec<Remarked>,
}
