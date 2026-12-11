//! What a picture's alignment is worked out from (ADR 0026): the looks at
//! each image, how many and which version last, and what was said of it.

use std::collections::BTreeMap;

use agent_cli_runtime::Refusal;
use agent_cli_runtime::changes::Log;
use lightbox_core::alignment::{Done, Looked, Remark, looked, since};
use lightbox_core::changed::Look;
use lightbox_core::view::Remarked;
use lightbox_core::{Answer, Fault, State};
use rusqlite::{Connection, OptionalExtension, params};

use crate::browse::{open, state_at};
use crate::review::geometry_at;
use crate::{Process, changed, failed, now, write};

/// `look`: the person's look at version `seq` of `image`, at `at`, else now,
/// and no later than now, counted or not ([`looked`]), with its change.
pub fn look(process: &Process, image: i64, seq: i64, at: Option<i64>) -> Result<Answer, Refusal> {
    let mut store = open(process)?;
    let mut transaction = write(&mut store, false)?;
    let version: Option<i64> = transaction
        .query_row(
            "SELECT id FROM versions WHERE image = ?1 AND seq = ?2",
            [image, seq],
            |row| row.get(0),
        )
        .optional()
        .map_err(failed)?;
    let Some(version) = version else {
        let fault = Fault::not_found(&format!("image {image} version {seq}"));
        return Ok(Answer::refused(vec![fault]));
    };
    let before = changed::read::<Look>(&transaction, image)?;
    let after = looked(
        before.as_ref(),
        image,
        version,
        at.map_or(now(), |at| at.min(now())),
    );
    transaction
        .execute(
            "INSERT OR REPLACE INTO looks (image, count, version, counted_at, looked_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                image,
                after.count,
                version,
                after.counted_at,
                after.looked_at
            ],
        )
        .map_err(failed)?;
    let edit = changed::edit(image, before.as_ref(), Some(&after))?;
    transaction.append(edit.as_slice())?;
    transaction.commit().map_err(failed)?;
    Ok(Answer::Looked(Looked {
        image,
        looks: after.count,
        version: seq,
    }))
}

/// The looks at each image looked at, with the number of the version last
/// looked at.
pub(crate) fn looks(connection: &Connection) -> Result<BTreeMap<i64, (Look, i64)>, Refusal> {
    let mut statement = connection
        .prepare(
            "SELECT l.image, l.count, l.version, l.counted_at, l.looked_at, v.seq
             FROM looks l JOIN versions v ON v.id = l.version",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map([], |row| {
            let look = Look {
                image: row.get(0)?,
                count: row.get(1)?,
                version: row.get(2)?,
                counted_at: row.get(3)?,
                looked_at: row.get(4)?,
            };
            Ok((look.image, (look, row.get(5)?)))
        })
        .map_err(failed)?;
    rows.collect::<Result<_, _>>().map_err(failed)
}

/// `said`, what was said of each image: each comment, and each `needs_change`
/// with no comment beside it, which speaks by its review's summary (`id` 0).
const SAID: &str = "WITH said (image, seq, review, id, text, state, note,
        done_at, done_looks, x, y, width, height) AS (
    SELECT v.image, v.seq, c.review, c.id, c.text, c.state, c.note,
        coalesce(c.done_at, 0), coalesce(c.done_looks, 0), c.x, c.y, c.width, c.height
    FROM comments c JOIN versions v ON v.id = c.version
    UNION ALL
    SELECT v.image, v.seq, r.id, 0, r.summary, r.summary_state, r.summary_note,
        coalesce(vd.done_at, 0), coalesce(vd.done_looks, 0), NULL, NULL, NULL, NULL
    FROM verdicts vd JOIN versions v ON v.id = vd.version JOIN reviews r ON r.id = vd.review
    WHERE vd.verdict = 'needs_change' AND NOT EXISTS (
        SELECT 1 FROM comments c WHERE c.review = vd.review AND c.version = vd.version))";

/// What was said ([`SAID`]) of `image`, looked at as `look` says, the latest
/// first. Reading it marks nothing read.
pub(crate) fn said(
    connection: &Connection,
    image: i64,
    look: Option<&Look>,
) -> Result<Vec<Remarked>, Refusal> {
    let mut statement = connection
        .prepare_cached(&format!(
            "{SAID} SELECT review, r.submitted_at, seq, text, state, note, done_at, done_looks,
                 x, y, width, height, nullif(said.id, 0)
             FROM said JOIN reviews r ON r.id = review
             WHERE image = ?1 ORDER BY review DESC, said.id DESC"
        ))
        .map_err(failed)?;
    let rows = statement
        .query_map([image], |row| {
            let state = state_at(row, 4)?;
            let placed = row.get::<_, Option<i64>>(8)?.is_some();
            Ok(Remarked {
                id: row.get(12)?,
                review: row.get(0)?,
                submitted_at: row.get(1)?,
                version: row.get(2)?,
                geometry: placed.then(|| geometry_at(row, 8)).transpose()?,
                text: row.get(3)?,
                note: row.get(5)?,
                fresh: state == State::Done && since(look, row.get(6)?, row.get(7)?) == 0,
                state,
            })
        })
        .map_err(failed)?;
    rows.collect::<Result<_, _>>().map_err(failed)
}

/// What was said ([`SAID`]) of each image something was said of. The change
/// of one done has landed once `landed`, the latest version and batch that
/// drew each image and counts (ADR 0015), is newer than the version remarked
/// on and no clean, non-awaited batch descending from it had drawn a newer
/// version by then without landing.
pub(crate) fn remarks(
    connection: &Connection,
    landed: impl Fn(i64) -> Option<(i64, i64)>,
) -> Result<BTreeMap<i64, Vec<Remark>>, Refusal> {
    let mut statement = connection
        .prepare(&format!(
            "{SAID} SELECT image, seq, id > 0, state = 'done', done_at, done_looks FROM said"
        ))
        .map_err(failed)?;
    let mut pending = connection
        .prepare(
            "SELECT EXISTS (
                 SELECT 1 FROM batch_images bi
                 JOIN batches b ON b.id = bi.batch
                 JOIN versions v ON v.id = bi.version
                 WHERE bi.image = ?1 AND b.dirty = 0 AND b.awaited = 0 AND b.landed = 0
                   AND b.created_at <= ?2 AND v.seq > ?3
                   AND EXISTS (SELECT 1 FROM json_each(b.descends) WHERE value = ?4)
             )",
        )
        .map_err(failed)?;
    let mut rows = statement.query([]).map_err(failed)?;
    let mut remarks: BTreeMap<i64, Vec<Remark>> = BTreeMap::new();
    while let Some(row) = rows.next().map_err(failed)? {
        let image: i64 = row.get(0).map_err(failed)?;
        let seq: i64 = row.get(1).map_err(failed)?;
        let comment: bool = row.get(2).map_err(failed)?;
        let is_done: bool = row.get(3).map_err(failed)?;
        let done = if is_done {
            let at: i64 = row.get(4).map_err(failed)?;
            let looks: u32 = row.get(5).map_err(failed)?;
            let landed = match landed(image) {
                Some((landed_seq, landed_batch)) if landed_seq > seq => !pending
                    .query_row(params![image, at, landed_seq, landed_batch], |row| {
                        row.get::<_, bool>(0)
                    })
                    .map_err(failed)?,
                _ => false,
            };
            Some(Done { at, looks, landed })
        } else {
            None
        };
        remarks
            .entry(image)
            .or_default()
            .push(Remark { comment, done });
    }
    Ok(remarks)
}
