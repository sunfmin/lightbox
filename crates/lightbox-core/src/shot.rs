//! What a picture shows, as its renderer says in a manifest beside it:
//! the screen, the state of that screen, and the variant it was rendered
//! in. `add` reads the manifests on the client and sends each image's
//! with it; the batch page groups by them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{BINARY, Change, Fault, Refusal};

/// The manifest's file name, in a directory of images or one above them.
pub const MANIFEST: &str = "lightbox.json";

/// The manifest's `kind`.
pub const KIND: &str = "lightbox.manifest";

/// What one picture shows: its screen, the state of that screen, its
/// variant, each dimension it was rendered in by name, such as
/// `{"language": "ar", "appearance": "dark"}`, and its scale, the pixels
/// it was rendered at to a point (a CSS pixel), such as 3 for an iPhone's;
/// 1 when left out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Shot {
    pub screen: String,
    pub state: String,
    #[serde(default)]
    pub variants: BTreeMap<String, String>,
    #[serde(default = "one")]
    pub scale: u32,
}

/// A picture's scale when its manifest gives none.
fn one() -> u32 {
    1
}

/// A renderer's manifest: each image under its directory, by its path
/// from there, `/` between its parts, and what it shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub kind: String,
    pub version: u32,
    pub images: BTreeMap<String, Shot>,
}

impl Manifest {
    /// What is wrong with it, the manifest at `file`: a kind or version
    /// lightbox does not read, or an image with no screen, no state, a
    /// dimension or value of its variant empty, or a scale below 1.
    pub fn faults(&self, file: &str) -> Vec<Fault> {
        let mut faults = Vec::new();
        if self.kind != KIND || self.version != 1 {
            let message = format!(
                "{file} is of the kind `{}`, version {}: lightbox reads `{KIND}`, version 1",
                self.kind, self.version
            );
            faults.push(Fault::bad_manifest(message));
        }
        for (path, shot) in &self.images {
            let blank = shot.screen.trim().is_empty()
                || shot.state.trim().is_empty()
                || shot
                    .variants
                    .iter()
                    .any(|(name, value)| name.trim().is_empty() || value.trim().is_empty());
            if path.is_empty() || blank {
                let message = format!(
                    "{file} names `{path}` with an empty path, screen, state, or variant's name or value"
                );
                faults.push(Fault::bad_manifest(message));
            }
            if shot.scale == 0 {
                let message = format!("{file} gives `{path}` the scale 0: a scale is 1 or more");
                faults.push(Fault::bad_manifest(message));
            }
        }
        faults
    }
}

/// A variant as the store writes it, and as the batch page counts how
/// often the project's images were rendered in it: a JSON object, its
/// names in order.
pub fn variant_key(variant: &BTreeMap<String, String>) -> String {
    serde_json::to_string(variant).unwrap_or_default()
}

/// What a batch did to a screen's state, from what it did to each of its
/// pictures: what it did to each when that is one thing, else changed;
/// none for no picture.
pub fn together(outcomes: impl IntoIterator<Item = Change>) -> Option<Change> {
    let mut outcomes = outcomes.into_iter();
    let first = outcomes.next()?;
    Some(if outcomes.all(|outcome| outcome == first) {
        first
    } else {
        Change::Changed
    })
}

impl Fault {
    /// A manifest `add` cannot read: `message` says which and why.
    pub fn bad_manifest(message: String) -> Fault {
        let fix = format!(
            "write each {MANIFEST} as `{BINARY} add --help` describes it, from the render test's own declarations"
        );
        Fault::new(Refusal::BadManifest, message, fix)
    }
}
