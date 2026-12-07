//! A review, as the person submits it from the browse pages, and the
//! feedback agents read of it: each comment on a point or a region of one
//! version, in the image's pixels; a verdict per version; one summary.

use serde::{Deserialize, Serialize};

use crate::{BINARY, Fault, Refusal};

/// What the person judged one version: it may stand, or it needs a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// It may stand: it becomes the image's baseline.
    Pass,
    /// It needs a change.
    NeedsChange,
}

impl Verdict {
    /// How the store writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Pass => "pass",
            Verdict::NeedsChange => "needs_change",
        }
    }

    /// What the store wrote, read back; none for anything else.
    pub fn parse(text: &str) -> Option<Verdict> {
        match text {
            "pass" => Some(Verdict::Pass),
            "needs_change" => Some(Verdict::NeedsChange),
            _ => None,
        }
    }
}

/// Where on an image a comment is, in its pixels from the top left corner:
/// a point, or a region from its top left corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(tag = "shape", rename_all = "snake_case", deny_unknown_fields)]
pub enum Geometry {
    Point {
        x: u32,
        y: u32,
    },
    Region {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    },
}

impl Geometry {
    /// Its parts: `x`, `y`, and a region's `width` and `height`.
    pub fn parts(self) -> (u32, u32, Option<(u32, u32)>) {
        match self {
            Geometry::Point { x, y } => (x, y, None),
            Geometry::Region {
                x,
                y,
                width,
                height,
            } => (x, y, Some((width, height))),
        }
    }

    /// The geometry the store's columns hold: `x`, `y`, and a region's
    /// `width` and `height`, none for a point; none for a width without a
    /// height, or a value no pixel is.
    pub fn of(x: i64, y: i64, size: Option<(i64, i64)>) -> Option<Geometry> {
        let (x, y) = (u32::try_from(x).ok()?, u32::try_from(y).ok()?);
        Some(match size {
            None => Geometry::Point { x, y },
            Some((width, height)) => Geometry::Region {
                x,
                y,
                width: u32::try_from(width).ok()?,
                height: u32::try_from(height).ok()?,
            },
        })
    }
}

/// Whether `geometry` lies on an image `width` by `height`: a point on one
/// of its pixels; a region of at least one pixel, wholly inside it.
pub fn inside(geometry: Geometry, width: u32, height: u32) -> bool {
    match geometry {
        Geometry::Point { x, y } => x < width && y < height,
        Geometry::Region {
            x,
            y,
            width: across,
            height: down,
        } => {
            0 < across
                && 0 < down
                && x as u64 + across as u64 <= width as u64
                && y as u64 + down as u64 <= height as u64
        }
    }
}

/// A comment's state, or a review summary's: unread until `feedback`
/// prints it, read, then done once an agent says so.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum State {
    Unread,
    Read,
    Done,
}

impl State {
    /// How the store writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            State::Unread => "unread",
            State::Read => "read",
            State::Done => "done",
        }
    }

    /// What the store wrote, read back; none for anything else.
    pub fn parse(text: &str) -> Option<State> {
        match text {
            "unread" => Some(State::Unread),
            "read" => Some(State::Read),
            "done" => Some(State::Done),
            _ => None,
        }
    }
}

/// A review as the person submits it: of a batch, or of the versions it
/// names alone; one summary; and for each version judged, its verdict and
/// its comments.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Review {
    /// The batch reviewed; none for a set of versions of its own.
    pub batch: Option<i64>,
    /// What the person says of the whole review; may be empty.
    pub summary: String,
    pub images: Vec<Judged>,
    /// The text items judged (ADR 0013); none for none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub texts: Vec<crate::text::TextJudged>,
}

/// `lightbox submit` reads a review as this kind.
impl agent_cli_runtime::input::Format for Review {
    const KIND: &'static str = "lightbox.review";
    const VERSION: u32 = 1;
}

/// One version of an image in a review: its verdict, if any, and the
/// comments on it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Judged {
    /// The image, by its id in the browse pages.
    pub image: i64,
    /// The version judged, by its number.
    pub version: i64,
    pub verdict: Option<Verdict>,
    pub comments: Vec<Remark>,
}

/// A comment as the person writes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Remark {
    pub geometry: Geometry,
    pub text: String,
}

/// What `review` holds that no store can take, each a fault: no version,
/// no text item and no summary at all, a version judged twice, a version
/// with neither a verdict nor a comment, a comment with no text, and what
/// [`crate::text::judged_faults`] finds of its text items. Whether each
/// version is there, and each comment on it, the store answers.
pub fn faults(review: &Review) -> Vec<Fault> {
    let mut faults = Vec::new();
    if review.images.is_empty() && review.texts.is_empty() && review.summary.trim().is_empty() {
        let message = String::from("the review judges no version and has no summary");
        faults.push(Fault::bad_review(message));
    }
    faults.extend(crate::text::judged_faults(&review.texts));
    let mut seen: Vec<(i64, i64)> = Vec::new();
    for judged in &review.images {
        let at = (judged.image, judged.version);
        let named = format!("image {} version {}", judged.image, judged.version);
        if seen.contains(&at) {
            faults.push(Fault::bad_review(format!("{named} is judged twice")));
        }
        seen.push(at);
        if judged.verdict.is_none() && judged.comments.is_empty() {
            let message = format!("{named} has neither a verdict nor a comment");
            faults.push(Fault::bad_review(message));
        }
        for remark in &judged.comments {
            if remark.text.trim().is_empty() {
                let message = format!("a comment on {named} has no text");
                faults.push(Fault::bad_review(message));
            }
        }
    }
    faults
}

impl Fault {
    /// A review the store cannot take, `message` saying why.
    pub fn bad_review(message: String) -> Fault {
        let fix = String::from(
            "judge each version once, with a verdict or a comment, each comment with text, on the image",
        );
        Fault::new(Refusal::BadReview, message, fix)
    }

    /// A comment on `named` (image `n` version `m`) past its edges,
    /// `width` by `height`.
    pub fn outside(named: &str, width: u32, height: u32) -> Fault {
        let message = format!("a comment on {named} is not on its {width}×{height} pixels");
        Fault::bad_review(message)
    }

    /// Review `review` asks something of an agent, or one has it: `undo`
    /// leaves it.
    pub fn not_undoable(review: i64) -> Fault {
        let message = format!("review {review} does more than pass, or an agent has it");
        let fix =
            String::from("judge its versions again in a new review: the latest verdict holds");
        Fault::new(Refusal::NotUndoable, message, fix)
    }

    /// `what`, a review, a comment, a batch or a version, is not in the
    /// store.
    pub fn not_found(what: &str) -> Fault {
        let message = format!("{what} is not in the store");
        let fix = format!(
            "name one the store holds: `{BINARY} serve` shows each batch and version, `{BINARY} feedback` each comment"
        );
        Fault::new(Refusal::NotFound, message, fix)
    }
}

/// One unread comment, as `feedback` prints it: where it is, what it says,
/// and its version's verdict. Its review's summary is printed on its own,
/// a `Summary`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Unread {
    /// The comment, as `done` takes it.
    pub id: i64,
    pub review: i64,
    pub project: String,
    pub path: String,
    /// The version commented on, by its number.
    pub version: i64,
    /// That version's image: an absolute path on the store's machine.
    pub file: String,
    pub geometry: Geometry,
    pub text: String,
    /// The verdict of the version in the review, if it has one.
    pub verdict: Option<Verdict>,
}

/// One review's unread summary, as `feedback` prints it beside the
/// comments: what the person said of the whole review, a comment or none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Summary {
    /// The review, as `done --summary` takes it.
    pub review: i64,
    pub summary: String,
}

/// What `done` marks: a comment, or a review's summary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Doable {
    /// The comment of this id.
    Comment(i64),
    /// The summary of the review of this id.
    Summary(i64),
    /// The verdict on the text item of this id (ADR 0013).
    Text(i64),
}

/// `submit`'s answer: the review's id, each comment's, and where the
/// review went.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Submitted {
    pub review: i64,
    pub comments: Vec<i64>,
    pub delivery: crate::Delivery,
}

/// `undo`'s answer: the review, and how many passes it took back, 0 for
/// one undone before.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Undone {
    pub undone: i64,
    pub passes: usize,
}

/// `done`'s answer: the comment, its state, and the agent's note.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Marked {
    pub id: i64,
    pub state: State,
    pub note: Option<String>,
}

/// `done --summary`'s answer: the review, its summary's state, and the
/// agent's note.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct MarkedSummary {
    pub review: i64,
    pub state: State,
    pub note: Option<String>,
}
