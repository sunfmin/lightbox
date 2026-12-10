//! What lightbox's writes change, each kind of thing as `lightbox
//! changes` holds it before and after (`agent-cli help database`,
//! "Changes"): a row of the store, its fields as the store keeps them. A
//! write appends one change for each thing it created or changed, none for
//! one it left as it was. None of them holds a field marked personal: a
//! submitter is the login name of the machine an image was added on, as a
//! commit names its author.

use serde::{Deserialize, Serialize};

use crate::display::{Appearance, Display, Language, Theme, Width};
use crate::{State, TextVerdict, Verdict};

/// A batch: what one `add` submitted, whether a `lightbox review` awaits
/// its review, whether its worktree had changes not committed, and
/// whether its commit has landed on its project's proving branch (ADR
/// 0011).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Batch {
    pub id: i64,
    /// Its project, as `add` answered it.
    pub project: String,
    pub worktree: String,
    pub branch: Option<String>,
    pub commit: Option<String>,
    pub submitter: String,
    /// When it was added, in seconds since the epoch.
    pub created_at: i64,
    pub awaited: bool,
    #[serde(default)]
    pub dirty: bool,
    #[serde(default)]
    pub landed: bool,
}

impl Batch {
    /// The kind of thing it is, as its changes name it.
    pub const KIND: &'static str = "batch";
}

/// A version of an image: the one a batch made, new or changed. Its id is
/// the store's, which a comment and a verdict name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Version {
    pub id: i64,
    /// The image's id, as the desk names it.
    pub image: i64,
    pub project: String,
    /// The image's path in its worktree.
    pub path: String,
    /// Its number in the image's history, from 1.
    pub seq: i64,
    pub sha256: String,
    pub width: u32,
    pub height: u32,
    /// The pixels it was rendered at to a point, as its manifest said.
    pub scale: u32,
    /// What the commits say changed in it (ADR 0029), empty while none does;
    /// none for one nothing is asked of: new, a clash, or stored before.
    #[serde(default)]
    pub texts: Option<Vec<crate::described::Said>>,
}

impl Version {
    /// The kind of thing it is, as its changes name it.
    pub const KIND: &'static str = "version";
}

/// A review: opened by `lightbox review` or submitted, where it was
/// delivered, and its summary's state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub id: i64,
    pub batch: Option<i64>,
    pub summary: String,
    /// When it was submitted, in seconds since the epoch; none while a
    /// `lightbox review` awaits it.
    pub submitted_at: Option<i64>,
    /// `pending`, `delivered`, `undelivered` or `nothing_to_act_on`.
    pub delivery: String,
    /// The issue it was delivered to, `<checkout>#<n>`.
    pub issue: Option<String>,
    /// The issue it was sent to as a comment: the one it joined, or, not
    /// delivered, one that may hold the comment.
    pub asked: Option<String>,
    /// Not delivered, the checkout it was being filed on as a new issue,
    /// which may hold it.
    #[serde(default)]
    pub filing: Option<String>,
    /// Why it was not delivered.
    pub reason: Option<String>,
    pub summary_state: State,
    pub summary_note: Option<String>,
}

impl Review {
    /// The kind of thing it is, as its changes name it.
    pub const KIND: &'static str = "review";
}

/// A verdict a review gave a version. Its changes name it
/// `<review>:<version>`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Judgement {
    pub review: i64,
    /// The version's id.
    pub version: i64,
    pub verdict: Verdict,
    /// Of a `needs_change` with no comment beside it, as a comment's: its
    /// review's summary done.
    #[serde(default)]
    pub done_at: Option<i64>,
    #[serde(default)]
    pub done_looks: Option<u32>,
}

impl Judgement {
    /// The kind of thing it is, as its changes name it.
    pub const KIND: &'static str = "verdict";
}

/// A comment a review made on a version, at a point (`width` and
/// `height` none) or on a region, and its state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Comment {
    pub id: i64,
    pub review: i64,
    /// The version's id.
    pub version: i64,
    pub x: i64,
    pub y: i64,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub text: String,
    pub state: State,
    pub note: Option<String>,
    /// When it was done, in seconds since the epoch, and how many looks at
    /// its image were counted then (ADR 0026).
    #[serde(default)]
    pub done_at: Option<i64>,
    #[serde(default)]
    pub done_looks: Option<u32>,
}

impl Comment {
    /// The kind of thing it is, as its changes name it.
    pub const KIND: &'static str = "comment";
}

/// The person's looks at an image (ADR 0026). Its changes name it by the
/// image's id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Look {
    pub image: i64,
    /// How many are counted.
    pub count: u32,
    /// The id of the version last looked at.
    pub version: i64,
    /// When the last one counted was, in seconds since the epoch.
    pub counted_at: i64,
    /// When the last one was, counted or not.
    pub looked_at: i64,
}

impl Look {
    /// The kind of thing it is, as its changes name it.
    pub const KIND: &'static str = "look";
}

/// What the person set of the desk: one thing, its id 1.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub id: i64,
    /// The languages they read the desk in; none for every language.
    pub languages: Vec<String>,
    /// The width and the appearance they look at the pictures in.
    pub width: Width,
    pub appearance: Appearance,
    /// The desk's own theme, and the language of its words.
    pub theme: Theme,
    pub desk_language: Language,
}

impl Settings {
    /// The width, the appearance and the desk's own, as `display` answers them.
    pub fn display(&self) -> Display {
        Display {
            width: self.width,
            appearance: self.appearance,
            theme: self.theme,
            language: self.desk_language,
        }
    }

    /// The kind of thing it is, as its changes name it.
    pub const KIND: &'static str = "settings";
}

/// A text item `add-text` added (ADR 0013), about the version of the id
/// `version`, if any.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Text {
    pub id: i64,
    pub project: String,
    pub title: String,
    pub body: String,
    /// The version's id.
    pub version: Option<i64>,
    pub worktree: String,
    pub branch: Option<String>,
    pub commit: Option<String>,
    pub submitter: String,
    /// When it was added, in seconds since the epoch.
    pub created_at: i64,
}

impl Text {
    /// The kind of thing it is, as its changes name it.
    pub const KIND: &'static str = "text";
}

/// The verdict a review gave a text item, and its state. Its changes name
/// it by the item's id: an item is judged once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TextJudgement {
    pub text: i64,
    pub review: i64,
    pub verdict: TextVerdict,
    pub note: String,
    pub state: State,
    pub done_note: Option<String>,
}

impl TextJudgement {
    /// The kind of thing it is, as its changes name it.
    pub const KIND: &'static str = "text_verdict";
}
