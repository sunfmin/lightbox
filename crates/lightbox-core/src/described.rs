//! What a commit says changed in the pictures (ADR 0029): its trailers
//! [`TRAILER`], each naming the screen, the screen state or the path it is
//! of, then what changed there, in words the person understands.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::Shot;
use crate::deleted::under;

/// The trailer's key in a commit's message.
pub const TRAILER: &str = "Screen-Change";

/// One trailer of a commit a batch's HEAD descends from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Told {
    pub commit: String,
    /// What it is of: `<screen>/<state>`, a screen, or a picture's path or a
    /// directory's, from the worktree's root.
    pub of: String,
    pub text: String,
}

/// What one commit said changed in a version, as the store keeps it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Said {
    pub commit: String,
    pub text: String,
}

impl Told {
    /// `commit`'s trailer of the value `value`, `<of>: <text>`; none for one
    /// that names nothing or says nothing.
    pub fn parse(commit: &str, value: &str) -> Option<Told> {
        let (of, text) = value.split_once(": ")?;
        let (of, text) = (of.trim(), text.trim());
        if of.is_empty() || text.is_empty() {
            return None;
        }
        Some(Told {
            commit: commit.to_owned(),
            of: of.to_owned(),
            text: text.to_owned(),
        })
    }

    /// Whether it is of the picture at `path`, which shows `shot`.
    fn names(&self, path: &str, shot: Option<&Shot>) -> bool {
        let shown = match shot {
            Some(shot) => self.of == shot.screen || self.of == name(path, Some(shot)),
            None => false,
        };
        shown || under(path, &self.of)
    }
}

/// What a trailer calls the picture at `path`, which shows `shot`: its
/// screen state, else its path.
pub fn name(path: &str, shot: Option<&Shot>) -> String {
    match shot {
        Some(shot) => format!("{}/{}", shot.screen, shot.state),
        None => path.to_owned(),
    }
}

/// What `told`, the trailers a batch comes after, says of the picture at
/// `path`, which shows `shot`, that is news: of no commit in `known`, those
/// the batch it is measured against came after.
pub fn news(told: &[Told], known: &[String], path: &str, shot: Option<&Shot>) -> Vec<Said> {
    let mut news = Vec::new();
    for one in told {
        if !known.contains(&one.commit) && one.names(path, shot) {
            news.push(Said {
                commit: one.commit.clone(),
                text: one.text.clone(),
            });
        }
    }
    news
}

/// A version of an image: the one it was made from, by its number, none for
/// the first; and what the commits say changed in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub previous: Option<i64>,
    pub texts: Vec<Said>,
}

/// An image's versions, by their numbers.
pub type History = BTreeMap<i64, Link>;

/// What the commits say changed from the version `before` to `version`, the
/// latest first, each text once: in every version between, as each was made
/// from the one before; in `version` alone where that does not lead to
/// `before`, a version of another branch.
pub fn since(history: &History, version: i64, before: i64) -> Vec<String> {
    let (mut between, mut own) = (Vec::new(), Vec::new());
    let mut at = version;
    while let Some(link) = history.get(&at) {
        for said in &link.texts {
            if !between.contains(&said.text) {
                between.push(said.text.clone());
            }
        }
        if at == version {
            own = between.clone();
        }
        match link.previous {
            Some(previous) if previous == before => return between,
            // A version is made from one numbered before it.
            Some(previous) if previous < at => at = previous,
            _ => break,
        }
    }
    own
}
