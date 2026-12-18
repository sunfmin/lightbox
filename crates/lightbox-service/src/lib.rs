//! `lightbox`'s effect crate: `handle` answers every command. It reads the
//! world, asks `lightbox_core` what to do, and does it; the binary calls it
//! in-process, and with `serve` a server calls it for a client.
//!
//! It keeps the tool's store with `agent_cli_runtime::db::Store`, migrated
//! by `lightbox_core::STEPS` each time it opens it, and each image's bytes
//! in `blobs/` beside it, a file named by their sha256.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, Write};

use std::path::{Path, PathBuf};

pub mod agent;
mod alignment;
pub mod browse;
mod changed;
mod delivery;
mod described;
mod difference;
mod gap;
pub mod inbox;
mod landed;
mod language;
mod look;
pub mod receipt;
mod review;
pub mod settings;
pub mod text;
pub mod thumbnail;

use agent_cli_runtime::Refusal;
use agent_cli_runtime::changes::{Changes, Edit, Log};
use agent_cli_runtime::db::Store;
use agent_cli_runtime::stream::Events;
use rusqlite::OptionalExtension;
use rusqlite::TransactionBehavior::{Deferred, Immediate};
use sha2::{Digest, Sha256};

// Apart from the imports above, so its place does not hang on the name.
use crate::changed::Tracked;
use lightbox_core::described::Said;
use lightbox_core::{
    Added, BINARY, Batch, Clash, Fault, Finding, STEPS, Seen, StoreReport, TABLES, Waiting,
};
use lightbox_core::{Answer, Request};

/// What the process that runs `handle` was given, on its own machine: where
/// its store is (`--db`; else `lightbox`'s environment or XDG data
/// directory, as the runtime finds it), the factorium it runs, and, in
/// `serve`, the bounded background worker that measures picture differences.
#[derive(Clone, Debug, Default)]
pub struct Process {
    /// `--db`.
    pub db: Option<PathBuf>,
    /// The program run as factorium, for its checkouts and to deliver
    /// reviews; None runs `factorium` as `PATH` finds it. One that is not
    /// there reads as no factorium on this host.
    pub tracker: Option<String>,
    differences: Option<difference::Worker>,
}

impl Process {
    /// A short-lived process using `db`: spawns no background worker, so
    /// exiting never strands `.claim` files.
    pub fn new(db: Option<PathBuf>) -> Self {
        Process {
            db,
            tracker: None,
            differences: None,
        }
    }

    /// Attaches a bounded background worker for measuring differences apart
    /// from the pages in `serve`.
    pub fn serving(mut self) -> Self {
        self.differences = Some(difference::Worker::new());
        self
    }

    /// Stops any background worker, discarding unstarted jobs and waiting
    /// for an in-flight measurement to remove its claim before returning.
    pub fn stop(&self) {
        if let Some(worker) = &self.differences {
            worker.stop();
        }
    }

    /// The program run as factorium.
    pub(crate) fn tracker(&self) -> &str {
        self.tracker
            .as_deref()
            .unwrap_or(lightbox_core::agent::TRACKER)
    }
}

/// Answers `request`: the one function every command runs through.
/// A stream command emits on `events`; the others do not. None reads
/// `input`.
pub fn handle(
    process: &Process,
    request: Request,
    input: &mut dyn BufRead,
    events: &mut Events<'_>,
) -> Answer {
    // `changes` reads no input: no command does.
    let _ = input;
    match request {
        Request::Doctor => doctor(process),
        Request::DbExport => export(process).unwrap_or_else(Answer::from),
        Request::Add { batch, dry_run } => {
            add(process, batch, dry_run, false).unwrap_or_else(Answer::from)
        }
        Request::AddText { text } => text::add(process, text).unwrap_or_else(Answer::from),
        Request::Review { batch } => add(process, batch, false, true).unwrap_or_else(Answer::from),
        Request::Awaited { review } => {
            review::awaited(process, review).unwrap_or_else(Answer::from)
        }
        Request::Submit { review } => review::submit(process, review).unwrap_or_else(Answer::from),
        Request::Feedback { review } => {
            review::feedback(process, review).unwrap_or_else(Answer::from)
        }
        Request::Done { done, note } => {
            review::done(process, done, note).unwrap_or_else(Answer::from)
        }
        Request::Deliver { review } => match delivery::deliver(process, review) {
            Ok(Some(delivered)) => Answer::Redelivered(delivered),
            Ok(None) => Answer::refused(vec![Fault::not_found(&format!(
                "submitted review {review}"
            ))]),
            Err(refusal) => Answer::from(refusal),
        },
        Request::Inbox => inbox::inbox(process).map_or_else(Answer::from, Answer::Inbox),
        Request::Alignment(asked) => {
            alignment::alignment(process, asked).map_or_else(Answer::from, Answer::Alignment)
        }
        Request::Next(asked) => gap::next(process, &asked)
            .map_or_else(Answer::from, |next| Answer::Next(Box::new(next))),
        Request::Deleted { project } => match browse::deleted::of(process, &project) {
            Ok(Some(deleted)) => Answer::Deleted(deleted),
            Ok(None) => Answer::refused(vec![Fault::not_found(&format!("project {project}"))]),
            Err(refusal) => Answer::from(refusal),
        },
        Request::Languages { choose } => {
            language::languages(process, choose).unwrap_or_else(Answer::from)
        }
        Request::Display {
            width,
            appearance,
            theme,
            language,
        } => settings::display(process, width, appearance, theme, language)
            .map_or_else(Answer::from, Answer::Display),
        Request::Look { image, version, at } => {
            look::look(process, image, version, at).unwrap_or_else(Answer::from)
        }
        Request::Changes(command) => match Changes::new(BINARY, process.db.as_deref(), STEPS) {
            Ok(changes) => changes.answer(command, events),
            Err(refusal) => refusal.into(),
        },
    }
}

/// Answers `request` as [`handle`] does, none of it a stream: what a page
/// and the commands' own calls run.
pub fn answer(process: &Process, request: Request) -> Answer {
    let (input, output) = (&mut std::io::empty(), &mut std::io::sink());
    handle(process, request, input, &mut Events::to(output))
}

/// The store's file: `--db`, else as the runtime finds it.
pub fn store(process: &Process) -> Result<PathBuf, Refusal> {
    Store::path(BINARY, process.db.as_deref())
}

/// The directory of the blobs: `blobs/` beside the store's file.
fn blobs(process: &Process) -> Result<PathBuf, Refusal> {
    beside(process, "blobs")
}

/// The directory `name` beside the store's file.
fn beside(process: &Process, name: &str) -> Result<PathBuf, Refusal> {
    let path = store(process)?;
    let dir = path.parent().unwrap_or(Path::new("."));
    Ok(dir.join(name))
}

/// `doctor`: opens the store, migrating it, and counts the rows of each
/// table and the blobs' bytes; what stops it is a finding. It reads the
/// LaunchAgent too, and whether `serve` answers where it listens.
fn doctor(process: &Process) -> Answer {
    let base = std::env::var("DEV_PORT_BASE").ok();
    let agent = agent::report(lightbox_core::port(base.as_deref()));
    let mut findings = Vec::new();
    let read = Store::open(BINARY, process.db.as_deref(), STEPS).and_then(|mut store| {
        Ok((
            report(process, &mut store)?,
            alternating(process, store.connection())?,
        ))
    });
    let store = match read {
        Ok((store, alternating)) => {
            findings.extend(alternating);
            Some(store)
        }
        Err(refusal) => {
            findings.push(Finding {
                finding: refusal.message(),
                fix: refusal.fix(),
            });
            None
        }
    };
    findings.extend(agent.findings());
    Answer::Doctor {
        findings,
        store,
        agent: Box::new(agent),
    }
}

/// What the store holds: each table's rows, and the blobs.
fn report(process: &Process, store: &mut Store) -> Result<StoreReport, Refusal> {
    let mut tables = BTreeMap::new();
    for table in TABLES {
        let count = store
            .connection()
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get::<_, i64>(0)
            })
            .map_err(failed)?;
        tables.insert((*table).to_owned(), count.unsigned_abs());
    }
    let (mut blobs_count, mut blob_bytes) = (0u64, 0u64);
    let dir = blobs(process)?;
    // No directory yet is no blob.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries {
            let entry = entry.map_err(|error| io(&dir, &error))?;
            // A blob being written is named with a dot first.
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let metadata = entry
                .metadata()
                .map_err(|error| io(&entry.path(), &error))?;
            blobs_count += 1;
            blob_bytes += metadata.len();
        }
    }
    Ok(StoreReport {
        tables,
        blobs: blobs_count,
        blob_bytes,
    })
}

/// Each image whose variant sets, as its latest [`RECENT`] batches a
/// manifest named it in recorded them, alternate (ADR 0010): a finding
/// naming its project, its path and those sets. One deleted (ADR 0016) is
/// left out; no batch is marked landed, as `doctor` changes nothing.
///
/// [`RECENT`]: lightbox_core::RECENT
fn alternating(
    process: &Process,
    connection: &rusqlite::Connection,
) -> Result<Vec<Finding>, Refusal> {
    let mut statement = connection
        .prepare(
            "SELECT p.origin, i.path, p.id, i.id, bi.variants FROM (SELECT image, batch, variants,
                     row_number() OVER (PARTITION BY image ORDER BY batch DESC) AS latest
                 FROM batch_images WHERE variants IS NOT NULL) bi
             JOIN images i ON i.id = bi.image JOIN projects p ON p.id = i.project
             WHERE bi.latest <= ?1 ORDER BY p.origin, i.path, bi.batch",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map([lightbox_core::RECENT], |row| {
            let image = (row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?);
            Ok((image, row.get(4)?))
        })
        .map_err(failed)?;
    let mut sets: BTreeMap<(String, String, i64, i64), Vec<String>> = BTreeMap::new();
    for row in rows {
        let (image, set) = row.map_err(failed)?;
        sets.entry(image).or_default().push(set);
    }
    sets.retain(|_, sets| lightbox_core::alternates(sets));
    let owners: BTreeSet<i64> = sets.keys().map(|(_, _, owner, _)| *owner).collect();
    for owner in owners {
        let gone = browse::deleted::gone(
            connection,
            owner,
            &landed::landing(process, connection, owner)?,
        )?;
        sets.retain(|(_, _, _, image), _| !gone.contains_image(*image));
    }
    Ok((sets.iter())
        .map(|((project, path, _, _), sets)| Finding::alternating(project, path, sets))
        .collect())
}

/// `db export`: the whole store, as JSON, and the cursor of its changes,
/// read with it.
fn export(process: &Process) -> Result<Answer, Refusal> {
    let export = Store::open(BINARY, process.db.as_deref(), STEPS)?.export()?;
    Ok(Answer::Exported {
        version: export["version"].clone(),
        tables: export["tables"].clone(),
        cursor: export["cursor"].as_str().unwrap_or_default().to_owned(),
    })
}

/// One image of the batch, read: its hash and size, and its bytes.
struct Read<'a> {
    path: String,
    sha256: String,
    width: u32,
    height: u32,
    bytes: &'a [u8],
    /// What it shows, as its manifest said.
    shot: Option<&'a lightbox_core::Shot>,
}

/// `add` and `review`: each image hashed and sized, then one transaction reads
/// each one's latest version, the core decides what the batch does to it, each
/// new version's blob is written, and only then the rows that point at it
/// are committed, with their changes: the batch, each version it made, and when
/// `awaited` its opened unsubmitted review. With `dry_run` the same reads and
/// the same decisions, and no blob, no row and no change. How far what it
/// redrew differs is measured once the store's lock is let go (skipped when
/// `awaited`, which answers `Waiting`).
fn add(process: &Process, batch: Batch, dry_run: bool, awaited: bool) -> Result<Answer, Refusal> {
    let Some(project) = lightbox_core::project(&batch.origin) else {
        let root = batch.worktree.as_str();
        let fault = Fault::no_origin(root, root);
        return Ok(Answer::refused(vec![fault]));
    };
    let mut read = Vec::new();
    let mut faults = Vec::new();
    for image in &batch.images {
        match lightbox_core::dimensions(&image.file.bytes) {
            Some((width, height)) => read.push(Read {
                path: image.path.clone(),
                sha256: hex(&Sha256::digest(&image.file.bytes)),
                width,
                height,
                bytes: &image.file.bytes,
                shot: image.shot.as_ref(),
            }),
            None => faults.push(Fault::bad_image(&image.path)),
        }
    }
    if !faults.is_empty() {
        return Ok(Answer::refused(faults));
    }
    let blobs = blobs(process)?;
    let mut store = Store::open(BINARY, process.db.as_deref(), STEPS)?;
    let (agreed, gaps) = match awaited {
        true => (BTreeMap::new(), Vec::new()),
        false => (
            alignment::agreed(process, store.connection(), &project, &read)?,
            gap::gaps(process, store.connection(), &project, &batch)?,
        ),
    };
    let mut transaction = write(&mut store, dry_run)?;
    let id: i64 = transaction
        .query_row("SELECT coalesce(max(id), 0) + 1 FROM batches", [], |row| {
            row.get(0)
        })
        .map_err(failed)?;
    let mut commits: Vec<&str> = batch.commit.as_deref().into_iter().collect();
    commits.extend(batch.ancestors.iter().map(String::as_str));
    let commits = serde_json::Value::from(commits).to_string();
    let (mut seen, mut texts, mut unsaid) = (Vec::new(), Vec::new(), Vec::new());
    for image in &read {
        let measured = against(&transaction, &project, &image.path, &commits, &batch, id)?;
        let last = measured.as_ref().map_or(0, |measured| measured.last);
        let pair = measured
            .as_ref()
            .map(|measured| (measured.seq, measured.sha256.as_str()));
        let variants = image
            .shot
            .map(|shot| lightbox_core::shot::variant_key(&shot.variants));
        let rendered = measured
            .as_ref()
            .and_then(|measured| measured.rendered.clone());
        let apart = lightbox_core::apart(rendered.as_deref(), variants.as_deref());
        // Decoded only when the bytes differ from those measured against.
        let unseen = pair.is_some_and(|(_, kept)| {
            kept != image.sha256 && difference::unseen(&blobs, kept, image.bytes)
        });
        let Some((outcome, version)) =
            lightbox_core::change(pair, last, &image.sha256, apart, unseen)
        else {
            return Err(Refusal::Store {
                message: format!("{} has as many versions as the store can count", image.path),
            });
        };
        let clash = match (outcome, rendered, image.shot) {
            (lightbox_core::Change::Clash, Some(rendered), Some(shot)) => Some(Clash {
                against: variant_set(&rendered, id, &image.path)?,
                variants: shot.variants.clone(),
            }),
            _ => None,
        };
        let said = described::describe(&batch.told, image, outcome, measured.as_ref())?;
        // Unchanged, the batch saw the version kept, its bytes too.
        let sha256 = match (outcome, pair) {
            (lightbox_core::Change::Unchanged, Some((_, kept))) => kept,
            _ => image.sha256.as_str(),
        };
        let one = Seen {
            path: image.path.clone(),
            outcome,
            version,
            against: measured.as_ref().map(|measured| measured.seq),
            sha256: sha256.to_owned(),
            width: image.width,
            height: image.height,
            clash,
        };
        if !awaited && let (Some([]), Some(measured)) = (said.as_deref(), &measured) {
            let compared = described::unsaid(&transaction, image, &one, measured)?;
            unsaid.extend(compared.map(|compared| (image, compared)));
        }
        seen.push(one);
        texts.push(said);
    }
    let redrawn = match awaited {
        true => Vec::new(),
        false => alignment::redrawn(&transaction, &agreed, &read, &seen)?,
    };
    if !dry_run {
        let mut edits = persist(
            &transaction,
            &blobs,
            (id, awaited),
            (&project, &commits),
            &batch,
            &read,
            (&seen, &texts),
        )?;
        let waiting = if awaited {
            let (waiting, opened) = review::written(&transaction, Some(id), "", None)?;
            edits.extend(opened);
            Some(waiting)
        } else {
            None
        };
        transaction.append(&edits)?;
        transaction.commit().map_err(failed)?;
        if let Some(waiting) = waiting {
            return Ok(Answer::Waiting(Waiting { waiting, batch: id }));
        }
    }
    let aligned = alignment::visibly(process, redrawn)?;
    let (undescribed, misplaced) = described::undescribed(process, unsaid, &batch.misplaced)?;
    Ok(Answer::Added(Box::new(Added {
        batch: id,
        project,
        images: seen,
        aligned,
        undescribed,
        misplaced,
        gaps,
    })))
}

/// The version an image is measured against, and the image's latest.
struct Measured {
    seq: i64,
    sha256: String,
    /// The variant set it was rendered in, as [`rendered_in`] reads it.
    rendered: Option<String>,
    /// The image's latest version's `seq`.
    last: i64,
    /// The image's id.
    image: i64,
    /// The commits whose trailers the batch that saw it came after, a JSON
    /// array; and whether it was changed and no commit said how (ADR 0029).
    told: String,
    silent: bool,
}

/// The variant set the version `against` (an SQL expression of its row's
/// id) was rendered in, as seen by the batch `batch` (one of its id), as
/// an SQL expression: what the latest batch before it that saw that
/// version recorded (ADR 0010), as `variant_key` writes it; null when no
/// manifest named it there.
pub(crate) fn rendered_in(against: &str, batch: &str) -> String {
    format!(
        "(SELECT seen.variants FROM batch_images seen
             WHERE seen.version = {against} AND seen.batch < {batch}
             ORDER BY seen.batch DESC LIMIT 1)"
    )
}

/// A variant set batch `batch` read from the store, as `variant_key` wrote
/// it, for the image at `path`.
pub(crate) fn variant_set(
    key: &str,
    batch: i64,
    path: &str,
) -> Result<BTreeMap<String, String>, Refusal> {
    serde_json::from_str(key).map_err(|error| Refusal::Store {
        message: format!("batch {batch} read the variant `{key}` of {path}: {error}"),
    })
}

/// The version `batch` measures the image at `path` of `project` against
/// (ADR 0006), and the image's latest version's `seq`: the version the
/// latest batch at one of `commits` (a JSON array) saw; with none, the
/// latest of its worktree and branch; with none, the latest. None for an
/// image the store has no version of. `id` is the batch's own id.
fn against(
    transaction: &rusqlite::Transaction<'_>,
    project: &str,
    path: &str,
    commits: &str,
    batch: &Batch,
    id: i64,
) -> Result<Option<Measured>, Refusal> {
    transaction
        .query_row(
            &format!(
                "SELECT m.seq, m.sha256, {}, v.seq, i.id, m.texts IS '[]',
                 (SELECT b.told FROM batch_images bi JOIN batches b ON b.id = bi.batch
                  WHERE bi.version = m.id AND b.id = coalesce(s.batch, b.id)
                  ORDER BY b.id DESC LIMIT 1)
             FROM versions v
             JOIN images i ON i.id = v.image JOIN projects p ON p.id = i.project
             LEFT JOIN batch_images s ON s.image = i.id AND s.batch = (SELECT b.id
                 FROM batch_images bi JOIN batches b ON b.id = bi.batch WHERE bi.image = i.id
                 AND {DESCENDS}
                 ORDER BY coalesce((SELECT min(key) FROM json_each(?3) WHERE value = b.commit_sha), 1000000) ASC, b.id DESC
                 LIMIT 1)
             JOIN versions m ON m.id = coalesce(s.version, v.id)
             WHERE p.origin = ?1 AND i.path = ?2 ORDER BY v.seq DESC LIMIT 1",
                rendered_in("m.id", "?6")
            ),
            rusqlite::params![project, path, commits, batch.worktree, batch.branch, id],
            |row| {
                Ok(Measured {
                    seq: row.get(0)?,
                    sha256: row.get(1)?,
                    rendered: row.get(2)?,
                    last: row.get(3)?,
                    image: row.get(4)?,
                    silent: row.get(5)?,
                    told: row.get(6)?,
                })
            },
        )
        .optional()
        .map_err(failed)
}

/// The batches `b` whose code a batch comes after (ADR 0006), as an SQL
/// condition: at one of its commits, `?3`, a JSON array, or of its
/// worktree, `?4`, and branch, `?5`.
const DESCENDS: &str = "(b.commit_sha IN (SELECT value FROM json_each(?3))
                      OR (b.worktree = ?4 AND b.branch IS ?5))";

/// Writes batch `id` of `project`, at `commits`, a JSON array: its row, each new version's blob, then
/// each image's rows, its version's `texts` where it has new ones, in
/// `transaction`, which the caller commits. Its changes: the batch created,
/// each version it made, and each it described.
fn persist(
    transaction: &rusqlite::Transaction<'_>,
    blobs: &Path,
    (id, awaited): (i64, bool),
    (project, commits): (&str, &str),
    batch: &Batch,
    read: &[Read<'_>],
    (seen, texts): (&[Seen], &[Option<Vec<Said>>]),
) -> Result<Vec<Edit>, Refusal> {
    let created_at = now();
    let mut versions = Vec::new();
    let mut described = Vec::new();
    // The commits whose trailers it comes after.
    let told: BTreeSet<&str> = batch.told.iter().map(|one| one.commit.as_str()).collect();
    // The flows as the repo declared them, as a JSON array; null without a
    // flow file.
    let flows = batch.declared.flows.as_ref().map(|flows| {
        serde_json::to_string(flows).expect("flows and steps contain only strings and lists")
    });
    transaction
        .execute(
            "INSERT OR IGNORE INTO projects (origin) VALUES (?1)",
            [&project],
        )
        .map_err(failed)?;
    transaction
        .execute(
            "INSERT INTO batches (id, worktree, branch, commit_sha, created_at, submitter,
                                  flows, dirty, directories, told, descends, project, awaited)
             VALUES (?1, ?4, ?5, ?2, ?6, ?7, ?8, ?9, ?10, ?11,
                     (SELECT json_group_array(b.id) FROM batches b
                      WHERE b.project = (SELECT id FROM projects WHERE origin = ?12)
                        AND (b.commit_sha IN (SELECT value FROM json_each(?3))
                             OR ((?3 = '[]' OR b.commit_sha IS NULL)
                                 AND b.worktree = ?4 AND b.branch IS ?5))),
                     (SELECT id FROM projects WHERE origin = ?12), ?13)",
            rusqlite::params![
                id,
                batch.commit,
                commits,
                batch.worktree,
                batch.branch,
                created_at,
                batch.submitter,
                flows,
                batch.dirty,
                serde_json::Value::from(batch.directories.clone()).to_string(),
                serde_json::Value::from_iter(told).to_string(),
                project,
                awaited,
            ],
        )
        .map_err(failed)?;
    for ((image, seen), texts) in read.iter().zip(seen).zip(texts) {
        if seen.outcome != lightbox_core::Change::Unchanged {
            stored(blobs, &image.sha256, image.bytes)?;
        }
        transaction
            .execute(
                "INSERT OR IGNORE INTO images (project, path)
                 SELECT id, ?2 FROM projects WHERE origin = ?1",
                rusqlite::params![project, seen.path],
            )
            .map_err(failed)?;
        let image_id: i64 = transaction
            .query_row(
                "SELECT i.id FROM images i JOIN projects p ON p.id = i.project
                 WHERE p.origin = ?1 AND i.path = ?2",
                rusqlite::params![project, seen.path],
                |row| row.get(0),
            )
            .map_err(failed)?;
        transaction
            .execute(
                "INSERT OR IGNORE INTO versions (image, seq, sha256, width, height, scale)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![
                    image_id,
                    seen.version,
                    seen.sha256,
                    seen.width,
                    seen.height,
                    image.shot.map_or(1, |shot| shot.scale),
                ],
            )
            .map_err(failed)?;
        let version: i64 = transaction
            .query_row(
                "SELECT id FROM versions WHERE image = ?1 AND seq = ?2",
                rusqlite::params![image_id, seen.version],
                |row| row.get(0),
            )
            .map_err(failed)?;
        let made = seen.outcome != lightbox_core::Change::Unchanged;
        let before = Tracked::<lightbox_core::changed::Version>::before(transaction, version)?;
        if let Some(texts) = texts {
            transaction
                .execute(
                    "UPDATE versions SET texts = ?2 WHERE id = ?1",
                    rusqlite::params![version, described::written(texts)],
                )
                .map_err(failed)?;
        }
        if made {
            versions.push(version);
        } else {
            described.extend(before.after(transaction)?);
        }
        transaction
            .execute(
                "INSERT INTO batch_images
                     (batch, image, version, outcome, against, screen, state, variants)
                 SELECT ?1, ?2, v.id, ?4, a.id, ?6, ?7, ?8 FROM versions v
                 LEFT JOIN versions a ON a.image = ?2 AND a.seq = ?5
                 WHERE v.image = ?2 AND v.seq = ?3",
                rusqlite::params![
                    id,
                    image_id,
                    seen.version,
                    seen.outcome.as_str(),
                    seen.against,
                    image.shot.map(|shot| &shot.screen),
                    image.shot.map(|shot| &shot.state),
                    image
                        .shot
                        .map(|shot| lightbox_core::shot::variant_key(&shot.variants)),
                ],
            )
            .map_err(failed)?;
    }
    if !versions.is_empty() {
        named(blobs)?;
    }
    let mut edits = Vec::new();
    edits.extend(changed::created::<lightbox_core::changed::Batch>(
        transaction,
        id,
    )?);
    for version in versions {
        edits.extend(changed::created::<lightbox_core::changed::Version>(
            transaction,
            version,
        )?);
    }
    edits.extend(described);
    Ok(edits)
}

/// Writes `bytes` as the file `name` in `dir`, a blob or a thumbnail,
/// unless it is there: written whole beside it under a name of its own,
/// this thread's, flushed, then moved over, so it is never there in part.
/// A move that fails while the file is there lost a race to a writer of the
/// same name, whose bytes are the same: stored all the same.
fn stored(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), Refusal> {
    let file = dir.join(name);
    if file.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(dir).map_err(|error| io(dir, &error))?;
    let (process, thread) = (std::process::id(), std::thread::current().id());
    let partial = dir.join(format!(".{name}.{process}.{thread:?}"));
    let written = std::fs::File::create(&partial).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()
    });
    if let Err(error) = written {
        let _ = std::fs::remove_file(&partial);
        return Err(io(&partial, &error));
    }
    if let Err(error) = std::fs::rename(&partial, &file) {
        let _ = std::fs::remove_file(&partial);
        if file.exists() {
            return Ok(());
        }
        return Err(io(&file, &error));
    }
    Ok(())
}

/// Flushes the names in `dir`, and its own: the rename that gave a blob its
/// name outlasts a power loss only once its directory is flushed, so this
/// comes before the commit of the rows that point at it. Windows flushes no
/// directory.
fn named(dir: &Path) -> Result<(), Refusal> {
    #[cfg(unix)]
    for dir in [dir, &dir.join("..")] {
        std::fs::File::open(dir)
            .and_then(|dir| dir.sync_all())
            .map_err(|error| io(dir, &error))?;
    }
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

/// The transaction of a write: it takes the lock before it reads, so no
/// other write comes between its read and its write; a dry run only reads.
fn write(store: &mut Store, dry_run: bool) -> Result<rusqlite::Transaction<'_>, Refusal> {
    let behavior = if dry_run { Deferred } else { Immediate };
    store
        .connection()
        .transaction_with_behavior(behavior)
        .map_err(failed)
}

/// Now, in seconds since the epoch, as the store writes a time.
fn now() -> i64 {
    std::time::UNIX_EPOCH.elapsed().map_or(0, |elapsed| {
        i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
    })
}

/// `bytes` in lower-case hex.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// What SQLite refused, as the runtime's refusal.
fn failed(error: rusqlite::Error) -> Refusal {
    Refusal::Store {
        message: error.to_string(),
    }
}

/// What the file system refused at `path`, as the runtime's refusal.
fn io(path: &Path, error: &std::io::Error) -> Refusal {
    Refusal::Store {
        message: format!("{}: {error}", path.display()),
    }
}

#[cfg(test)]
mod tests {
    use super::stored;

    #[test]
    fn malformed_variant_names_the_batch_picture_and_bad_value() {
        let refusal = super::variant_set("{", 42, "cart.png").unwrap_err();
        let agent_cli_runtime::Refusal::Store { message } = refusal else {
            panic!("{refusal:?}");
        };
        assert!(
            message.starts_with("batch 42 read the variant `{` of cart.png: EOF"),
            "{message}"
        );
    }

    #[test]
    fn stored_removes_partial_file_when_rename_fails() {
        let name = format!(
            "{}-stored-cleanup-{}",
            env!("CARGO_PKG_NAME"),
            std::process::id()
        );
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        // `.a` exists so creating `dir/.a/b.<pid>.<tid>` succeeds, while `dir/a`
        // does not exist so renaming it to `dir/a/b` fails.
        let dot_dir = dir.join(".a");
        std::fs::create_dir_all(&dot_dir).unwrap();
        let result = stored(&dir, "a/b", b"partial-bytes");
        let leftovers: Vec<_> = std::fs::read_dir(&dot_dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(result.is_err(), "rename into missing parent must fail");
        assert!(
            leftovers.is_empty(),
            "stored() left partial file(s) behind on rename failure: {leftovers:?}"
        );
    }
}
