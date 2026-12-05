//! `lightbox`'s effect crate: `handle` answers every command. It reads the
//! world, asks `lightbox_core` what to do, and does it; the binary calls it
//! in-process, and with `serve` a server calls it for a client.
//!
//! It keeps the tool's store with `agent_cli_runtime::db::Store`, migrated
//! by `lightbox_core::STEPS` each time it opens it, and each image's bytes
//! in `blobs/` beside it, a file named by their sha256.

use std::collections::BTreeMap;
use std::io::Write;

use std::path::{Path, PathBuf};

pub mod agent;
pub mod browse;
mod delivery;
mod review;

use agent_cli_runtime::Refusal;
use agent_cli_runtime::db::Store;
use rusqlite::OptionalExtension;
use rusqlite::TransactionBehavior::{Deferred, Immediate};
use sha2::{Digest, Sha256};

// Apart from the imports above, so its place does not hang on the name.
use lightbox_core::{
    Added, BINARY, Batch, Fault, Finding, STEPS, Seen, StoreReport, TABLES, Waiting,
};
use lightbox_core::{Answer, Request};

/// What the process that runs `handle` was given, on its own machine: where
/// its store is (`--db`; else `lightbox`'s environment or XDG data
/// directory, as the runtime finds it).
#[derive(Clone, Debug, Default)]
pub struct Process {
    /// `--db`.
    pub db: Option<PathBuf>,
}

/// Answers `request`: the one function every command runs through.
pub fn handle(process: &Process, request: Request) -> Answer {
    match request {
        Request::Doctor => doctor(process),
        Request::DbExport => export(process).unwrap_or_else(Answer::from),
        Request::Add { batch, dry_run } => {
            let ingest = if dry_run { Ingest::DryRun } else { Ingest::Add };
            add(process, batch, ingest).unwrap_or_else(Answer::from)
        }
        Request::Review { batch } => {
            add(process, batch, Ingest::Review).unwrap_or_else(Answer::from)
        }
        Request::Awaited { review } => {
            review::awaited(process, review).unwrap_or_else(Answer::from)
        }
        Request::Submit { review } => review::submit(process, review).unwrap_or_else(Answer::from),
        Request::Feedback { review } => {
            review::feedback(process, review).unwrap_or_else(Answer::from)
        }
        Request::Done { id, note } => review::done(process, id, note).unwrap_or_else(Answer::from),
    }
}

/// The store's file: `--db`, else as the runtime finds it.
pub fn store(process: &Process) -> Result<PathBuf, Refusal> {
    Store::path(BINARY, process.db.as_deref())
}

/// The directory of the blobs: `blobs/` beside the store's file.
fn blobs(process: &Process) -> Result<PathBuf, Refusal> {
    let path = store(process)?;
    let dir = path.parent().unwrap_or(Path::new("."));
    Ok(dir.join("blobs"))
}

/// `doctor`: opens the store, migrating it, and counts the rows of each
/// table and the blobs' bytes; what stops it is a finding. It reads the
/// LaunchAgent too, and whether `serve` answers where it listens.
fn doctor(process: &Process) -> Answer {
    let base = std::env::var("DEV_PORT_BASE").ok();
    let agent = agent::report(lightbox_core::port(base.as_deref()));
    let mut findings = Vec::new();
    let store = match report(process) {
        Ok(store) => Some(store),
        Err(refusal) => {
            findings.push(Finding {
                finding: refusal.message(),
                fix: refusal.fix(),
            });
            None
        }
    };
    findings.extend(agent.finding());
    Answer::Doctor {
        findings,
        store,
        agent: Box::new(agent),
    }
}

/// What the store holds: each table's rows, and the blobs.
fn report(process: &Process) -> Result<StoreReport, Refusal> {
    let mut store = Store::open(BINARY, process.db.as_deref(), STEPS)?;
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

/// `db export`: the whole store, as JSON.
fn export(process: &Process) -> Result<Answer, Refusal> {
    let export = Store::open(BINARY, process.db.as_deref(), STEPS)?.export()?;
    Ok(Answer::Exported {
        version: export["version"].clone(),
        tables: export["tables"].clone(),
    })
}

/// One image of the batch, read: its hash and size, and its bytes.
struct Read<'a> {
    path: String,
    sha256: String,
    width: u32,
    height: u32,
    bytes: &'a [u8],
}

/// What `add` does with a batch once it has decided it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ingest {
    /// Nothing: `add --dry-run` answers what it would write.
    DryRun,
    /// Writes it: `add`.
    Add,
    /// Writes it, and opens the review of it an agent waits for: `review`.
    Review,
}

/// `add`: each image hashed and sized, then one transaction reads each
/// one's latest version, the core decides what the batch does to it, each
/// new version's blob is written, and only then the rows that point at it
/// are committed. A dry run makes the same reads and the same decisions,
/// and writes no blob and no row; a review opens, in the same
/// transaction, the review of the batch an agent waits for.
fn add(process: &Process, batch: Batch, ingest: Ingest) -> Result<Answer, Refusal> {
    let dry_run = ingest == Ingest::DryRun;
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
            }),
            None => faults.push(Fault::bad_image(&image.path)),
        }
    }
    if !faults.is_empty() {
        return Ok(Answer::refused(faults));
    }
    let blobs = blobs(process)?;
    let mut store = Store::open(BINARY, process.db.as_deref(), STEPS)?;
    let transaction = write(&mut store, dry_run)?;
    let id: i64 = transaction
        .query_row("SELECT coalesce(max(id), 0) + 1 FROM batches", [], |row| {
            row.get(0)
        })
        .map_err(failed)?;
    let mut seen = Vec::new();
    for image in &read {
        let latest: Option<(i64, String)> = transaction
            .query_row(
                "SELECT v.seq, v.sha256 FROM versions v
                 JOIN images i ON i.id = v.image JOIN projects p ON p.id = i.project
                 WHERE p.origin = ?1 AND i.path = ?2 ORDER BY v.seq DESC LIMIT 1",
                rusqlite::params![project, image.path],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(failed)?;
        let latest = latest.as_ref().map(|(seq, sha)| (*seq, sha.as_str()));
        let Some((outcome, version)) = lightbox_core::change(latest, &image.sha256) else {
            return Err(Refusal::Store {
                message: format!("{} has as many versions as the store can count", image.path),
            });
        };
        seen.push(Seen {
            path: image.path.clone(),
            outcome,
            version,
            sha256: image.sha256.clone(),
            width: image.width,
            height: image.height,
        });
    }
    if dry_run {
        return Ok(Answer::Added(Added {
            batch: id,
            project,
            images: seen,
        }));
    }
    persist(&transaction, &blobs, id, &project, &batch, &read, &seen)?;
    if ingest == Ingest::Review {
        let waiting = review::open_awaited(&transaction, id)?;
        transaction.commit().map_err(failed)?;
        return Ok(Answer::Waiting(Waiting { waiting, batch: id }));
    }
    transaction.commit().map_err(failed)?;
    Ok(Answer::Added(Added {
        batch: id,
        project,
        images: seen,
    }))
}

/// Writes batch `id` of `project`: its row, each new version's blob, then
/// each image's rows, in `transaction`, which the caller commits.
fn persist(
    transaction: &rusqlite::Transaction<'_>,
    blobs: &Path,
    id: i64,
    project: &str,
    batch: &Batch,
    read: &[Read<'_>],
    seen: &[Seen],
) -> Result<(), Refusal> {
    let created_at = now();
    transaction
        .execute(
            "INSERT OR IGNORE INTO projects (origin) VALUES (?1)",
            [&project],
        )
        .map_err(failed)?;
    transaction
        .execute(
            "INSERT INTO batches (id, worktree, branch, commit_sha, created_at, submitter)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![
                id,
                batch.worktree,
                batch.branch,
                batch.commit,
                created_at,
                batch.submitter
            ],
        )
        .map_err(failed)?;
    for (image, seen) in read.iter().zip(seen) {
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
                "INSERT OR IGNORE INTO versions (image, seq, sha256, width, height)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![image_id, seen.version, seen.sha256, seen.width, seen.height],
            )
            .map_err(failed)?;
        transaction
            .execute(
                "INSERT INTO batch_images (batch, image, version, outcome)
                 SELECT ?1, ?2, id, ?4 FROM versions WHERE image = ?2 AND seq = ?3",
                rusqlite::params![id, image_id, seen.version, seen.outcome.as_str()],
            )
            .map_err(failed)?;
    }
    Ok(())
}

/// Writes `bytes` as the blob `sha256` in `dir`, unless it is there:
/// written whole beside it under a name of its own, flushed, then moved
/// over, so a blob is never there in part.
fn stored(dir: &Path, sha256: &str, bytes: &[u8]) -> Result<(), Refusal> {
    let blob = dir.join(sha256);
    if blob.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(dir).map_err(|error| io(dir, &error))?;
    let partial = dir.join(format!(".{sha256}.{}", std::process::id()));
    let written = std::fs::File::create(&partial).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()
    });
    written.map_err(|error| io(&partial, &error))?;
    std::fs::rename(&partial, &blob).map_err(|error| io(&blob, &error))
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
