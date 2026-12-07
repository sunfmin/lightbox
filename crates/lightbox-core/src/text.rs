//! A text item (ADR 0013): an expectation an agent wrote for the person to
//! accept or ignore, waiting in the inbox beside the pictures; how
//! `add-text` submits one, how a review judges one, and how `feedback`
//! prints the verdict.

use serde::{Deserialize, Serialize};

use crate::{BINARY, Fault, Refusal};

/// What `add-text` submits: the worktree it was run in, and the item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Text {
    /// The worktree's root, as git names it.
    pub worktree: String,
    /// Its origin's URL, which names the project, as `add`'s does.
    pub origin: String,
    pub branch: Option<String>,
    pub commit: Option<String>,
    pub submitter: String,
    /// One line, not empty.
    pub title: String,
    /// Markdown; may be empty.
    pub body: String,
    /// The image version it is about, as `add` answered it; none for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<About>,
}

/// An image version, as `add` names it: its path from the repo's root,
/// and its number.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct About {
    pub path: String,
    pub version: i64,
}

/// What a person judged a text item: the expectation holds, or it is
/// ignored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum TextVerdict {
    /// The expectation holds: its submitter turns it into a baseline.
    Accept,
    /// It is ignored, the note saying why.
    Ignore,
}

impl TextVerdict {
    /// How the store writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            TextVerdict::Accept => "accept",
            TextVerdict::Ignore => "ignore",
        }
    }

    /// What the store wrote, read back; none for anything else.
    pub fn parse(text: &str) -> Option<TextVerdict> {
        match text {
            "accept" => Some(TextVerdict::Accept),
            "ignore" => Some(TextVerdict::Ignore),
            _ => None,
        }
    }
}

/// A text item judged in a review: its verdict, and the person's note.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TextJudged {
    /// The item, as `add-text` answered it.
    pub text: i64,
    pub verdict: TextVerdict,
    /// Why; an ignore needs one.
    #[serde(default)]
    pub note: String,
}

/// `add-text`'s answer: the item, and its project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TextAdded {
    pub text: i64,
    pub project: String,
}

/// One unread text verdict, as `feedback` prints it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TextRead {
    /// The item, as `done --text` takes it.
    pub text: i64,
    pub review: i64,
    pub project: String,
    pub title: String,
    pub verdict: TextVerdict,
    pub note: String,
}

/// `done --text`'s answer: the item, its verdict's state, and the agent's
/// note.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct MarkedText {
    pub text: i64,
    pub state: crate::State,
    pub note: Option<String>,
}

/// What `text` holds that no store takes, each a fault: a title empty or
/// of more than one line.
pub fn faults(text: &Text) -> Vec<Fault> {
    let title = text.title.trim();
    if title.is_empty() || title.contains('\n') || title.contains('\r') {
        let message = String::from("a text item's title is empty or of more than one line");
        let fix = format!("give `{BINARY} add-text` a --title of one line");
        return vec![Fault::new(Refusal::BadText, message, fix)];
    }
    Vec::new()
}

/// What the texts `judged` of a review hold that no store takes, each a
/// fault: an item judged twice, an ignore with no note. Whether each item
/// is there, and waits still, the store answers.
pub fn judged_faults(judged: &[TextJudged]) -> Vec<Fault> {
    let mut faults = Vec::new();
    let mut seen: Vec<i64> = Vec::new();
    for one in judged {
        if seen.contains(&one.text) {
            faults.push(Fault::bad_review(format!(
                "text {} is judged twice",
                one.text
            )));
        }
        seen.push(one.text);
        if one.verdict == TextVerdict::Ignore && one.note.trim().is_empty() {
            let message = format!("text {} is ignored with no note", one.text);
            faults.push(Fault::bad_review(message));
        }
    }
    faults
}
