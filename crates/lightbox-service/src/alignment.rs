//! What an agent learns of the person's agreement (ADR 0027): `alignment`
//! answers how a project's pictures stand, and `add` names the aligned ones
//! it changed visibly.

use std::collections::BTreeMap;

use agent_cli_runtime::Refusal;
use lightbox_core::alignment::{ALIGNED, Asked, Level, Pictures, Standing, differs};
use lightbox_core::view::{Compared, Version};
use lightbox_core::{Change, Seen};
use rusqlite::{Connection, params};

use crate::browse::{open, project_id, versions_of};
use crate::inbox::standing;
use crate::landed::{landing, settle};
use crate::look::said;
use crate::{Process, Read, difference, failed};

/// `alignment`: the pictures `asked` for, each as it stands; none of a
/// project the store does not hold.
pub fn alignment(process: &Process, asked: Asked) -> Result<Pictures, Refusal> {
    let mut store = open(process)?;
    let connection = store.connection();
    let mut pictures = Vec::new();
    if let Some(id) = project_id(connection, &asked.project)? {
        let landing = settle(process, connection, Some(id))?;
        let found = standing(process, connection, id, &landing, |path, shows| {
            asked.holds(path, shows)
        })?;
        for one in found {
            let changed = one.changed();
            let look = one.look.as_ref().map(|(look, _)| look);
            let (screen, state) = one.shows.unzip();
            pictures.push(Standing {
                comments: said(connection, one.image, look)?,
                path: one.path,
                screen,
                state,
                variant: one.variant,
                version: one.compared.version.seq,
                alignment: one.stand.alignment.level,
                looks: one.stand.alignment.looks,
                changed,
            });
        }
    }
    pictures.sort_by(|a, b| {
        let key = |one: &Standing| (one.screen.clone(), one.state.clone(), one.variant.clone());
        key(a).cmp(&key(b)).then_with(|| a.path.cmp(&b.path))
    });
    Ok(Pictures {
        project: asked.project,
        pictures,
    })
}

/// The aligned pictures of a batch, by path: each one's image, and the number
/// of the version last looked at.
pub(crate) type Agreed = BTreeMap<String, (i64, i64)>;

/// Those of `read`, a batch of `project` not yet written, that are aligned.
/// It marks no batch landed, so a dry run reads as the write does; and asks
/// what lands only when one was looked at often enough.
pub(crate) fn agreed(
    process: &Process,
    connection: &Connection,
    project: &str,
    read: &[Read<'_>],
) -> Result<Agreed, Refusal> {
    let Some(id) = project_id(connection, project)? else {
        return Ok(Agreed::new());
    };
    let mut statement = connection
        .prepare(
            "SELECT i.path FROM looks l JOIN images i ON i.id = l.image
             WHERE i.project = ?1 AND l.count >= ?2",
        )
        .map_err(failed)?;
    let often = statement
        .query_map(params![id, ALIGNED], |row| row.get(0))
        .map_err(failed)?;
    let mut often: Vec<String> = often.collect::<Result<_, _>>().map_err(failed)?;
    often.retain(|path| read.iter().any(|image| image.path == *path));
    if often.is_empty() {
        return Ok(Agreed::new());
    }
    let landing = landing(process, connection, id)?;
    let found = standing(process, connection, id, &landing, |path, _| {
        often.iter().any(|one| one == path)
    })?;
    let aligned = (found.into_iter()).filter(|one| one.stand.alignment.level == Level::Aligned);
    Ok(aligned
        .filter_map(|one| Some((one.path, (one.image, one.look?.1))))
        .collect())
}

/// An aligned picture a batch drew anew: beside the version it was measured
/// against, and beside the one the person last looked at.
type Redrawn<'a> = (&'a Read<'a>, Vec<Compared>);

/// Those of `read` that are `agreed` and that the batch changed, as `seen`
/// says.
pub(crate) fn redrawn<'a>(
    connection: &Connection,
    agreed: &Agreed,
    read: &'a [Read<'a>],
    seen: &[Seen],
) -> Result<Vec<Redrawn<'a>>, Refusal> {
    let mut all = Vec::new();
    for (image, seen) in read.iter().zip(seen) {
        let Some(&(id, looked)) = agreed.get(&image.path) else {
            continue;
        };
        if seen.outcome != Change::Changed {
            continue;
        }
        let versions = versions_of(connection, Some(id), None)?.into_iter();
        let before = versions
            .map(|(_, version)| version)
            .filter(|version| Some(version.seq) == seen.against || version.seq == looked);
        let beside = before.map(|before| beside(before, image, seen.version));
        all.push((image, beside.collect()));
    }
    Ok(all)
}

/// `image`, drawn as its version `seq`, beside the version `before`.
pub(crate) fn beside(before: Version, image: &Read<'_>, seq: i64) -> Compared {
    Compared {
        version: Version {
            seq,
            sha256: image.sha256.clone(),
            width: image.width,
            height: image.height,
            ..before.clone()
        },
        baseline: Some(before),
        difference: None,
    }
}

/// The paths of those of `redrawn` the batch changed visibly: to the eye
/// apart both from what its code descends from, so the change is its own, and
/// from what the person last looked at, so it is not back as they agreed.
pub(crate) fn visibly(
    process: &Process,
    redrawn: Vec<Redrawn<'_>>,
) -> Result<Vec<String>, Refusal> {
    let mut paths = Vec::new();
    for (image, mut beside) in redrawn {
        for compared in &mut beside {
            difference::measure_now(process, compared, Some(image.bytes))?;
        }
        if beside.iter().all(differs) {
            paths.push(image.path.clone());
        }
    }
    Ok(paths)
}
