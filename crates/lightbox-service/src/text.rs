//! What the store does with text items (ADR 0013): `add-text` keeps one,
//! and the desk reads those of a project.

use agent_cli_runtime::Refusal;
use agent_cli_runtime::changes::Log;
use lightbox_core::changed::Text as TextRow;
use lightbox_core::text::faults;
use lightbox_core::view::{TextImage, TextShown};
use lightbox_core::{Answer, Fault, Text, TextAdded, TextVerdict};
use rusqlite::TransactionBehavior::Immediate;
use rusqlite::{Connection, OptionalExtension, params};

use crate::browse::{open, titled};
use crate::{Process, changed, failed, now};

/// `add-text`: `text` checked, the version it is about found in its
/// project, then its row written with its change.
pub fn add(process: &Process, text: Text) -> Result<Answer, Refusal> {
    let faulty = faults(&text);
    if !faulty.is_empty() {
        return Ok(Answer::refused(faulty));
    }
    let Some(project) = lightbox_core::project(&text.origin) else {
        let root = text.worktree.as_str();
        return Ok(Answer::refused(vec![Fault::no_origin(root, root)]));
    };
    let mut store = open(process)?;
    let mut transaction = store
        .connection()
        .transaction_with_behavior(Immediate)
        .map_err(failed)?;
    let version = match &text.image {
        None => None,
        Some(about) => {
            let found: Option<i64> = transaction
                .query_row(
                    "SELECT v.id FROM versions v JOIN images i ON i.id = v.image
                     JOIN projects p ON p.id = i.project
                     WHERE p.origin = ?1 AND i.path = ?2 AND v.seq = ?3",
                    params![project, about.path, about.version],
                    |row| row.get(0),
                )
                .optional()
                .map_err(failed)?;
            let Some(found) = found else {
                let named = format!("{project} {} version {}", about.path, about.version);
                return Ok(Answer::refused(vec![Fault::not_found(&named)]));
            };
            Some(found)
        }
    };
    transaction
        .execute(
            "INSERT OR IGNORE INTO projects (origin) VALUES (?1)",
            [&project],
        )
        .map_err(failed)?;
    let id: i64 = transaction
        .query_row(
            "INSERT INTO texts (project, title, body, version, worktree, branch, commit_sha,
                                submitter, created_at)
             SELECT id, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9 FROM projects WHERE origin = ?1
             RETURNING id",
            params![
                project,
                text.title.trim(),
                text.body,
                version,
                text.worktree,
                text.branch,
                text.commit,
                text.submitter,
                now()
            ],
            |row| row.get(0),
        )
        .map_err(failed)?;
    let edits: Vec<_> = changed::created::<TextRow>(&transaction, id)?
        .into_iter()
        .collect();
    transaction.append(&edits)?;
    transaction.commit().map_err(failed)?;
    Ok(Answer::TextAdded(TextAdded { text: id, project }))
}

/// Project `id`'s text items a review judged, the latest added first; none
/// when the store does not hold that project.
pub fn read(process: &Process, id: i64) -> Result<Option<Vec<TextShown>>, Refusal> {
    let mut store = open(process)?;
    let connection = store.connection();
    if crate::browse::project(connection, id)?.is_none() {
        return Ok(None);
    }
    let mut texts = shown(connection, id, false)?;
    texts.retain(|text| text.verdict.is_some());
    texts.reverse();
    Ok(Some(texts))
}

/// How many of project `id`'s text items a review judged.
pub(crate) fn judged(connection: &Connection, id: i64) -> Result<u32, Refusal> {
    connection
        .query_row(
            "SELECT count(*) FROM texts t JOIN text_verdicts tv ON tv.text = t.id
             WHERE t.project = ?1",
            [id],
            |row| row.get(0),
        )
        .map_err(failed)
}

/// Project `id`'s text items, the first first: only those no review
/// judged yet with `waiting`, else every one.
pub(crate) fn shown(
    connection: &Connection,
    id: i64,
    waiting: bool,
) -> Result<Vec<TextShown>, Refusal> {
    let mut statement = connection
        .prepare_cached(
            "SELECT t.id, t.title, t.body, t.submitter, t.branch, t.commit_sha, t.created_at,
                    i.id, i.path, v.seq, tv.verdict, tv.note,
                    (SELECT min(bi.batch) FROM batch_images bi WHERE bi.version = v.id)
             FROM texts t LEFT JOIN versions v ON v.id = t.version
             LEFT JOIN images i ON i.id = v.image
             LEFT JOIN text_verdicts tv ON tv.text = t.id
             WHERE t.project = ?1 AND (?2 = 0 OR tv.text IS NULL) ORDER BY t.id",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map(params![id, waiting], |row| {
            let image: Option<i64> = row.get(7)?;
            let verdict: Option<String> = row.get(10)?;
            Ok(TextShown {
                id: row.get(0)?,
                title: row.get(1)?,
                body: row.get(2)?,
                submitter: row.get(3)?,
                branch: row.get(4)?,
                commit: row.get(5)?,
                created_at: row.get(6)?,
                image: match image {
                    Some(image) => Some(TextImage {
                        image,
                        path: row.get(8)?,
                        title: String::new(),
                        seq: row.get(9)?,
                        batch: row.get(12)?,
                    }),
                    None => None,
                },
                verdict: verdict.as_deref().and_then(TextVerdict::parse),
                note: row.get(11)?,
            })
        })
        .map_err(failed)?;
    let mut texts: Vec<TextShown> = rows.collect::<Result<_, _>>().map_err(failed)?;
    for image in texts.iter_mut().filter_map(|text| text.image.as_mut()) {
        image.title = titled(connection, image.image, &image.path)?;
    }
    Ok(texts)
}

/// The text items no review judged yet, by project: its id, how many,
/// and when the first was added.
pub(crate) fn waiting(connection: &Connection) -> Result<Vec<(i64, u32, i64)>, Refusal> {
    let mut statement = connection
        .prepare_cached(
            "SELECT t.project, count(*), min(t.created_at) FROM texts t
             WHERE NOT EXISTS (SELECT 1 FROM text_verdicts tv WHERE tv.text = t.id)
             GROUP BY t.project",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .map_err(failed)?;
    rows.collect::<Result<_, _>>().map_err(failed)
}
