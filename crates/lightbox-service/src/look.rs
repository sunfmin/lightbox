//! What a picture's alignment is worked out from (ADR 0026): the looks at
//! each image, how many and which version last, and what was said of it.

use std::collections::BTreeMap;

use agent_cli_runtime::Refusal;
use agent_cli_runtime::changes::Log;
use lightbox_core::alignment::{Done, Looked, Remark, looked};
use lightbox_core::changed::Look;
use lightbox_core::{Answer, Fault};
use rusqlite::{Connection, OptionalExtension, params};

use crate::browse::open;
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

/// What was said of each image something was said of: each comment, and each
/// `needs_change` with no comment beside it, done with its review's summary.
/// The change of one done has landed once `landed`, the latest batch that
/// drew each image and counts (ADR 0015), is no older than the latest that
/// had drawn it by then.
pub(crate) fn remarks(
    connection: &Connection,
    landed: impl Fn(i64) -> Option<i64>,
) -> Result<BTreeMap<i64, Vec<Remark>>, Refusal> {
    let mut statement = connection
        .prepare(
            "WITH said (image, comment, done, at, looks) AS (
                 SELECT v.image, 1, c.state = 'done', c.done_at, c.done_looks
                 FROM comments c JOIN versions v ON v.id = c.version
                 UNION ALL
                 SELECT v.image, 0, r.summary_state = 'done', vd.done_at, vd.done_looks
                 FROM verdicts vd JOIN versions v ON v.id = vd.version
                 JOIN reviews r ON r.id = vd.review
                 WHERE vd.verdict = 'needs_change' AND NOT EXISTS (SELECT 1 FROM comments c
                     WHERE c.review = vd.review AND c.version = vd.version)
             )
             SELECT image, comment, done, coalesce(at, 0), coalesce(looks, 0),
                 (SELECT max(b.id) FROM batch_images bi JOIN batches b ON b.id = bi.batch
                  WHERE bi.image = said.image AND b.created_at <= said.at)
             FROM said",
        )
        .map_err(failed)?;
    let mut rows = statement.query([]).map_err(failed)?;
    let mut remarks: BTreeMap<i64, Vec<Remark>> = BTreeMap::new();
    while let Some(row) = rows.next().map_err(failed)? {
        let image = row.get(0).map_err(failed)?;
        let drawn: Option<i64> = row.get(5).map_err(failed)?;
        let done = Done {
            at: row.get(3).map_err(failed)?,
            looks: row.get(4).map_err(failed)?,
            landed: drawn <= landed(image),
        };
        let remark = Remark {
            comment: row.get(1).map_err(failed)?,
            done: row.get::<_, bool>(2).map_err(failed)?.then_some(done),
        };
        remarks.entry(image).or_default().push(remark);
    }
    Ok(remarks)
}
