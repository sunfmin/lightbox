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
use lightbox_core::view::{BatchPage, Compared, FlowShown, Picture, ScreenState, Shown};

use crate::{Process, beside, blobs, stored, thumbnail};

/// A claim older than this was left by a measure that died: a pair is
/// measured in well under a second.
const ABANDONED: Duration = Duration::from_secs(120);

/// Fills in each comparison `view` walks with its difference, as far as it is
/// known: another size at once, from the versions' sizes, the rest as
/// kept; then measures those not yet kept, apart.
pub(crate) fn fill(process: &Process, view: impl FnOnce(Each<'_>)) -> Result<(), Refusal> {
    let kept = beside(process, "differences")?;
    let mut unknown: Vec<(String, String)> = Vec::new();
    view(&mut |compared| {
        let pair = known(&kept, compared);
        unknown.extend(pair.filter(|pair| !unknown.contains(pair)));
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

/// Fills in `compared` with its difference now, measured here when it is not
/// kept: for an answer read once, which cannot wait for the next. `drawn` is
/// its version's bytes, where the store may not hold them yet.
pub(crate) fn measure_now(
    process: &Process,
    compared: &mut Compared,
    drawn: Option<&[u8]>,
) -> Result<(), Refusal> {
    let kept = beside(process, "differences")?;
    if let Some(pair) = known(&kept, compared) {
        let blobs = blobs(process)?;
        let after = match drawn {
            Some(bytes) => decoded(bytes),
            None => pixels(&blobs.join(&pair.1)),
        };
        let before = pixels(&blobs.join(&pair.0));
        compared.difference = between(before, after);
        // Not kept (a full disk), it is measured again.
        let _ = keep(&kept, &pair, compared.difference);
    }
    Ok(())
}

/// Fills in `compared` with its difference where that is known: by its
/// sizes, or as `kept` holds it; else answers the pair to measure.
fn known(kept: &Path, compared: &mut Compared) -> Option<(String, String)> {
    let (baseline, version) = (compared.baseline.as_ref()?, &compared.version);
    if (baseline.width, baseline.height) != (version.width, version.height) {
        compared.difference = Some(Difference::Resized);
        return None;
    }
    let pair = (baseline.sha256.clone(), version.sha256.clone());
    match read(kept, &pair) {
        Some(difference) => {
            compared.difference = difference;
            None
        }
        None => Some(pair),
    }
}

/// How `after` differs from `before`; none when one could not be decoded.
fn between(before: Option<Pixels>, after: Option<Pixels>) -> Option<Difference> {
    Some(measure(&before?, &after?))
}

/// Keeps the `difference` of `pair` in `kept`.
fn keep(
    kept: &Path,
    pair: &(String, String),
    difference: Option<Difference>,
) -> Result<(), Refusal> {
    let json = serde_json::to_vec(&difference).unwrap_or_default();
    stored(kept, &name(pair), &json)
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
    let difference = between(pixels(&blobs.join(before)), pixels(&blobs.join(after)));
    let stored = keep(kept, pair, difference);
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
    decoded(&std::fs::read(file).ok()?)
}

/// The pixels of the picture `bytes` hold, upright; none when they cannot be
/// decoded.
fn decoded(bytes: &[u8]) -> Option<Pixels> {
    let (picture, _) = thumbnail::decoded(bytes).ok()?;
    let rgba = picture.into_rgba8();
    Some(Pixels::new(rgba.dimensions(), rgba.into_raw()))
}

/// What [`fill`] does to each comparison a view holds.
pub(crate) type Each<'a> = &'a mut dyn FnMut(&mut Compared);

/// Each comparison of a batch's page.
pub(crate) fn batch(page: &mut BatchPage, each: Each<'_>) {
    flows(&mut page.flows, each);
    states(
        page.screens
            .iter_mut()
            .flat_map(|screen| &mut screen.states),
        each,
    );
    let clashes = page.clashes.iter_mut().map(|clashed| &mut clashed.shown);
    let others = page
        .directories
        .iter_mut()
        .flat_map(|directory| &mut directory.images);
    shown(clashes.chain(others), each);
}

/// Each comparison of `flows`' steps and the states under them.
pub(crate) fn flows(flows: &mut [FlowShown], each: Each<'_>) {
    for step in flows.iter_mut().flat_map(|flow| &mut flow.steps) {
        match &mut step.picture {
            Picture::Rendered { rendered } => states([rendered], each),
            Picture::Latest { latest } => {
                let variants = std::iter::once(&mut latest.variant).chain(&mut latest.beside);
                shown(variants.map(|variant| &mut variant.shown), each);
            }
            Picture::Gap => {}
        }
        states(&mut step.others, each);
    }
}

/// Each comparison of every variant of `states`.
fn states<'a>(states: impl IntoIterator<Item = &'a mut ScreenState>, each: Each<'_>) {
    let variants = states.into_iter().flat_map(|state| &mut state.variants);
    shown(variants.map(|variant| &mut variant.shown), each);
}

/// Each comparison of `images`.
fn shown<'a>(images: impl IntoIterator<Item = &'a mut Shown>, each: Each<'_>) {
    images
        .into_iter()
        .for_each(|image| each(&mut image.compared));
}
