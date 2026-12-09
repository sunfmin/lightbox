//! What the commits say changed in each picture a batch drew (ADR 0029): kept
//! with the version, and which changed pictures no commit says it of.

use std::collections::{BTreeMap, BTreeSet};

use agent_cli_runtime::Refusal;
use lightbox_core::alignment::differs;
use lightbox_core::described::{History, Link, Said, name, news};
use lightbox_core::view::Compared;
use lightbox_core::{Batch, Change, Seen};
use rusqlite::{Connection, OptionalExtension, params};

use crate::alignment::beside;
use crate::browse::versions;
use crate::{DESCENDS, Process, Read, difference, failed};

/// What `batch`, at `commits`, a JSON array, says of each of `read`, pictures
/// of `project` it did to as `seen` says. A version made keeps what the
/// commits since the batch it is measured against say; one no commit said
/// anything of takes it from the first batch after that does. None for a version
/// that keeps what it has.
pub(crate) fn describe(
    connection: &Connection,
    (project, commits): (&str, &str),
    batch: &Batch,
    read: &[Read<'_>],
    seen: &[Seen],
) -> Result<Vec<Option<Vec<Said>>>, Refusal> {
    let mut all = Vec::new();
    for (image, seen) in read.iter().zip(seen) {
        let known = known(connection, project, &image.path, commits, batch)?;
        let news = news(&batch.told, &known, &image.path, image.shot);
        let takes = match seen.outcome {
            Change::Changed => true,
            Change::New => !news.is_empty(),
            Change::Unchanged => silent(connection, project, seen)?,
            Change::Clash => false,
        };
        all.push(takes.then_some(news));
    }
    Ok(all)
}

/// The commits whose trailers the batch that the picture at `path` is measured
/// against came after: chosen as `against` chooses it (ADR 0006).
fn known(
    connection: &Connection,
    project: &str,
    path: &str,
    commits: &str,
    batch: &Batch,
) -> Result<Vec<String>, Refusal> {
    let told: Option<String> = connection
        .prepare_cached(&format!(
            "SELECT b.told FROM batch_images bi JOIN batches b ON b.id = bi.batch
             JOIN images i ON i.id = bi.image JOIN projects p ON p.id = i.project
             WHERE p.origin = ?1 AND i.path = ?2
             ORDER BY b.commit_sha IN (SELECT value FROM json_each(?3)) DESC,
                 {DESCENDS} DESC, b.id DESC LIMIT 1"
        ))
        .and_then(|mut statement| {
            let values = params![project, path, commits, batch.worktree, batch.branch];
            statement.query_row(values, |row| row.get(0)).optional()
        })
        .map_err(failed)?;
    told.map_or(Ok(Vec::new()), |told| json(&told))
}

/// Whether the version of `seen` was changed and no commit said how.
fn silent(connection: &Connection, project: &str, seen: &Seen) -> Result<bool, Refusal> {
    connection
        .prepare_cached(
            "SELECT 1 FROM versions v JOIN images i ON i.id = v.image
             JOIN projects p ON p.id = i.project
             WHERE p.origin = ?1 AND i.path = ?2 AND v.seq = ?3 AND v.texts = '[]'",
        )
        .and_then(|mut statement| statement.exists(params![project, seen.path, seen.version]))
        .map_err(failed)
}

/// A changed picture no commit says anything of, beside the version it was changed from.
pub(crate) type Silent<'a> = (&'a Read<'a>, Compared);

/// Those of `read` that `described` leaves with no text.
pub(crate) fn unsaid<'a>(
    connection: &Connection,
    project: &str,
    read: &'a [Read<'a>],
    seen: &[Seen],
    described: &[Option<Vec<Said>>],
) -> Result<Vec<Silent<'a>>, Refusal> {
    let mut all = Vec::new();
    for ((image, seen), described) in read.iter().zip(seen).zip(described) {
        if described.as_ref().is_none_or(|texts| !texts.is_empty()) {
            continue;
        }
        let id = connection
            .query_row(
                "SELECT i.id FROM images i JOIN projects p ON p.id = i.project
                 WHERE p.origin = ?1 AND i.path = ?2",
                [project, &image.path],
                |row| row.get(0),
            )
            .map_err(failed)?;
        let versions = versions(connection, id)?;
        let made = versions.iter().find(|one| one.seq == seen.version);
        let from = match seen.outcome {
            Change::Unchanged => made.and_then(|made| made.previous),
            _ => seen.against,
        };
        let before = versions.into_iter().find(|one| Some(one.seq) == from);
        all.extend(before.map(|before| (image, beside(before, image, seen.version))));
    }
    Ok(all)
}

/// What a trailer calls each of `unsaid` that changed visibly, once each.
pub(crate) fn undescribed(
    process: &Process,
    unsaid: Vec<Silent<'_>>,
) -> Result<Vec<String>, Refusal> {
    let mut names = BTreeSet::new();
    for (image, mut compared) in unsaid {
        let name = name(&image.path, image.shot);
        // One variant that changed is enough to ask for its state's text.
        if names.contains(&name) {
            continue;
        }
        difference::measure_now(process, &mut compared, Some(image.bytes))?;
        if differs(&compared) {
            names.insert(name);
        }
    }
    Ok(names.into_iter().collect())
}

/// The versions of image `image`, else of every image of `project`, each
/// image's as what the commits say is worked out from them.
pub(crate) fn histories(
    connection: &Connection,
    image: Option<i64>,
    project: Option<i64>,
) -> Result<BTreeMap<i64, History>, Refusal> {
    let mut statement = connection
        .prepare(
            "SELECT v.image, v.seq, a.seq, coalesce(v.texts, '[]') FROM versions v
             JOIN images i ON i.id = v.image
             JOIN batch_images bi ON bi.version = v.id AND bi.outcome != 'unchanged'
             LEFT JOIN versions a ON a.id = bi.against
             WHERE (?1 IS NULL OR v.image = ?1) AND (?2 IS NULL OR i.project = ?2)",
        )
        .map_err(failed)?;
    let mut rows = statement.query(params![image, project]).map_err(failed)?;
    let mut all: BTreeMap<i64, History> = BTreeMap::new();
    while let Some(row) = rows.next().map_err(failed)? {
        let read = || Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?));
        let (image, seq, previous, texts): (_, _, _, String) = read().map_err(failed)?;
        let texts = json(&texts)?;
        let history = all.entry(image).or_default();
        history.insert(seq, Link { previous, texts });
    }
    Ok(all)
}

/// `texts` as the store writes them.
pub(crate) fn written(texts: &[Said]) -> Result<String, Refusal> {
    serde_json::to_string(texts).map_err(|error| Refusal::Store {
        message: format!("what the commits said could not be written: {error}"),
    })
}

/// What the store wrote as JSON, read back.
fn json<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, Refusal> {
    serde_json::from_str(text).map_err(|error| Refusal::Store {
        message: format!("what the commits said, `{text}`, does not read: {error}"),
    })
}
