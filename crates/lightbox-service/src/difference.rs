//! How much each version a page shows differs from its baseline
//! (`lightbox_core::difference`, ADR 0020): measured once from the two
//! blobs, apart from the page, and kept in `differences/` beside the
//! store, a cache: deleted, it is measured again.
//!
//! A view carries what is kept. What is not yet kept is measured on a
//! thread of its own after the view is read, so no page waits on it; a
//! claim beside each pair being measured keeps a second view from
//! measuring it too.

use std::path::{Path, PathBuf};
use std::time::Duration;

use agent_cli_runtime::Refusal;
use lightbox_core::difference::{Difference, Pixels, measure};
use lightbox_core::view::{
    BatchPage, Card, Clashed, Compared, Comparison, Directory, FlowShown, Gathers, History, Latest,
    PendingImage, Picture, ProjectFlows, ProjectInbox, Screen, ScreenState, Shown, StepShown,
    Variant,
};

use crate::{Process, beside, blobs, stored, thumbnail};

/// A claim older than this was left by a measure that died: a pair is
/// measured in well under a second.
const ABANDONED: Duration = Duration::from_secs(120);

/// Fills in each comparison of `view` with its difference, as far as it is
/// known: another size at once, from the versions' sizes, the rest as
/// kept; then measures those not yet kept, apart.
pub(crate) fn fill(process: &Process, view: &mut impl Carries) -> Result<(), Refusal> {
    let kept = beside(process, "differences")?;
    let mut unknown: Vec<(String, String)> = Vec::new();
    view.each(&mut |compared| {
        let Some(baseline) = &compared.baseline else {
            return;
        };
        let version = &compared.version;
        if (baseline.width, baseline.height) != (version.width, version.height) {
            compared.difference = Some(Difference::Resized);
            return;
        }
        let pair = (baseline.sha256.clone(), version.sha256.clone());
        match read(&kept, &pair) {
            Some(difference) => compared.difference = difference,
            None if !unknown.contains(&pair) => unknown.push(pair),
            None => {}
        }
    });
    if !unknown.is_empty() {
        let blobs = blobs(process)?;
        std::thread::spawn(move || {
            for pair in unknown {
                // Not measured (a full disk), it is when next shown.
                let _ = measured(&blobs, &kept, &pair);
            }
        });
    }
    Ok(())
}

/// The file `pair` is kept in, in `kept`.
fn name((before, after): &(String, String)) -> String {
    format!("{before}-{after}")
}

/// What `kept` holds of `pair`: none when it is not measured yet; within,
/// none when one of the two could not be decoded.
fn read(kept: &Path, pair: &(String, String)) -> Option<Option<Difference>> {
    let bytes = std::fs::read(kept.join(name(pair))).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Measures `pair` from its blobs in `blobs`, and keeps it in `kept`,
/// unless it is kept, or another is measuring it.
fn measured(blobs: &Path, kept: &Path, pair: &(String, String)) -> Result<(), Refusal> {
    let name = name(pair);
    if kept.join(&name).exists() {
        return Ok(());
    }
    std::fs::create_dir_all(kept).map_err(|error| crate::io(kept, &error))?;
    let Some(claim) = claimed(kept.join(format!(".{name}.claim"))) else {
        return Ok(());
    };
    let (before, after) = pair;
    let difference = match (pixels(&blobs.join(before)), pixels(&blobs.join(after))) {
        (Some(before), Some(after)) => Some(measure(&before, &after)),
        _ => None,
    };
    let json = serde_json::to_vec(&difference).unwrap_or_default();
    let stored = stored(kept, &name, &json);
    let _ = std::fs::remove_file(claim);
    stored
}

/// `claim`, made: none when another made it and is not past
/// [`ABANDONED`].
fn claimed(claim: PathBuf) -> Option<PathBuf> {
    let made = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&claim);
    if made.is_ok() {
        return Some(claim);
    }
    let age = std::fs::metadata(&claim)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok());
    match age {
        Some(age) if age < ABANDONED => None,
        // Taken over, its time made now.
        _ => std::fs::write(&claim, b"").ok().map(|()| claim),
    }
}

/// The pixels of the picture in `file`, upright; none when it cannot be
/// read or decoded.
fn pixels(file: &Path) -> Option<Pixels> {
    let bytes = std::fs::read(file).ok()?;
    let (picture, _) = thumbnail::decoded(&bytes).ok()?;
    let rgba = picture.into_rgba8();
    Some(Pixels::new(rgba.dimensions(), rgba.into_raw()))
}

/// A view, or a part of one, that holds a version beside its baseline.
pub(crate) trait Carries {
    /// Calls `each` with every comparison it holds.
    fn each(&mut self, each: &mut dyn FnMut(&mut Compared));
}

impl Carries for Compared {
    fn each(&mut self, each: &mut dyn FnMut(&mut Compared)) {
        each(self);
    }
}

impl<T: Carries> Carries for Vec<T> {
    fn each(&mut self, each: &mut dyn FnMut(&mut Compared)) {
        for one in self {
            one.each(each);
        }
    }
}

impl Carries for Shown {
    fn each(&mut self, each: &mut dyn FnMut(&mut Compared)) {
        self.compared.each(each);
    }
}

impl Carries for Variant {
    fn each(&mut self, each: &mut dyn FnMut(&mut Compared)) {
        self.shown.each(each);
    }
}

impl Carries for Clashed {
    fn each(&mut self, each: &mut dyn FnMut(&mut Compared)) {
        self.shown.each(each);
    }
}

impl Carries for ScreenState {
    fn each(&mut self, each: &mut dyn FnMut(&mut Compared)) {
        self.variants.each(each);
    }
}

impl Carries for Screen {
    fn each(&mut self, each: &mut dyn FnMut(&mut Compared)) {
        self.states.each(each);
    }
}

impl Carries for Directory {
    fn each(&mut self, each: &mut dyn FnMut(&mut Compared)) {
        self.images.each(each);
    }
}

impl Carries for Latest {
    fn each(&mut self, each: &mut dyn FnMut(&mut Compared)) {
        self.variant.each(each);
        self.beside.each(each);
    }
}

impl Carries for StepShown {
    fn each(&mut self, each: &mut dyn FnMut(&mut Compared)) {
        match &mut self.picture {
            Picture::Rendered { rendered } => rendered.each(each),
            Picture::Latest { latest } => latest.each(each),
            Picture::Gap => {}
        }
        self.others.each(each);
    }
}

impl Carries for FlowShown {
    fn each(&mut self, each: &mut dyn FnMut(&mut Compared)) {
        self.steps.each(each);
    }
}

impl Carries for Card {
    fn each(&mut self, each: &mut dyn FnMut(&mut Compared)) {
        match &mut self.gathers {
            Gathers::Flow { flow } => flow.each(each),
            Gathers::Screen { screen } => screen.each(each),
            Gathers::Directory { directory } => directory.each(each),
        }
    }
}

impl Carries for PendingImage {
    fn each(&mut self, each: &mut dyn FnMut(&mut Compared)) {
        self.compared.each(each);
    }
}

impl Carries for BatchPage {
    fn each(&mut self, each: &mut dyn FnMut(&mut Compared)) {
        self.flows.each(each);
        self.screens.each(each);
        self.clashes.each(each);
        self.directories.each(each);
    }
}

impl Carries for ProjectFlows {
    fn each(&mut self, each: &mut dyn FnMut(&mut Compared)) {
        self.flows.each(each);
    }
}

impl Carries for ProjectInbox {
    fn each(&mut self, each: &mut dyn FnMut(&mut Compared)) {
        self.cards.each(each);
        self.clashes.each(each);
    }
}

impl Carries for History {
    fn each(&mut self, each: &mut dyn FnMut(&mut Compared)) {
        self.versions.each(each);
    }
}

impl Carries for Comparison {
    fn each(&mut self, each: &mut dyn FnMut(&mut Compared)) {
        self.compared.each(each);
    }
}
