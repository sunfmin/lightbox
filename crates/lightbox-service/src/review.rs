//! What the store does with reviews: `submit` keeps one the person made
//! and delivers it, `feedback` prints the unread comments and marks them read, and `done`
//! marks one done with the agent's note.

use agent_cli_runtime::Refusal;
use agent_cli_runtime::db::Store;
use lightbox_core::review::{faults, inside};
use lightbox_core::{
    Answer, Fault, Geometry, Marked, Review, State, Submitted, Unread, Verdict, Waiting,
};
use rusqlite::TransactionBehavior::Immediate;
use rusqlite::{OptionalExtension, Transaction, params};

use crate::browse::open;
use crate::delivery::deliver;
use crate::{Process, failed, now};

/// `submit`: `review` checked whole, then its row, its verdicts and its
/// comments written in one transaction.
pub fn submit(process: &Process, review: Review) -> Result<Answer, Refusal> {
    let mut faults = faults(&review);
    if !faults.is_empty() {
        return Ok(Answer::refused(faults));
    }
    let mut store = open(process)?;
    let transaction = locked(&mut store)?;
    if let Some(batch) = review.batch
        && !exists(&transaction, "SELECT 1 FROM batches WHERE id = ?1", batch)?
    {
        faults.push(Fault::not_found(&format!("batch {batch}")));
    }
    // Each judged version's row and size, in the review's order.
    let mut versions = Vec::new();
    for judged in &review.images {
        let named = format!("image {} version {}", judged.image, judged.version);
        let row: Option<(i64, u32, u32)> = transaction
            .query_row(
                "SELECT id, width, height FROM versions WHERE image = ?1 AND seq = ?2",
                params![judged.image, judged.version],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(failed)?;
        let Some((id, width, height)) = row else {
            faults.push(Fault::not_found(&named));
            continue;
        };
        let off = judged
            .comments
            .iter()
            .filter(|remark| !inside(remark.geometry, width, height));
        faults.extend(off.map(|_| Fault::outside(&named, width, height)));
        versions.push(id);
    }
    if !faults.is_empty() {
        return Ok(Answer::refused(faults));
    }
    let id = kept(&transaction, &review)?;
    let mut comments = Vec::new();
    for (judged, version) in review.images.iter().zip(versions) {
        if let Some(verdict) = judged.verdict {
            transaction
                .execute(
                    "INSERT INTO verdicts (review, version, verdict) VALUES (?1, ?2, ?3)",
                    params![id, version, verdict.as_str()],
                )
                .map_err(failed)?;
        }
        for remark in &judged.comments {
            let (x, y, size) = remark.geometry.parts();
            let (width, height) = size.unzip();
            transaction
                .execute(
                    "INSERT INTO comments (review, version, x, y, width, height, text)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![id, version, x, y, width, height, remark.text],
                )
                .map_err(failed)?;
            comments.push(transaction.last_insert_rowid());
        }
    }
    transaction.commit().map_err(failed)?;
    // Delivered once it is in the store, outside its lock: the issue is
    // filed by another process.
    let delivery = deliver(process, id)?;
    Ok(Answer::Submitted(Submitted {
        review: id,
        comments,
        delivery,
    }))
}

/// The row of `review`, written in `transaction`: the review of its batch
/// a `lightbox review` opened, if still unsubmitted, submitted now; else a
/// new one. Where it goes is `deliver`'s, from its batch.
fn kept(transaction: &Transaction<'_>, review: &Review) -> Result<i64, Refusal> {
    let opened: Option<i64> = transaction
        .query_row(
            "UPDATE reviews SET summary = ?2, submitted_at = ?3 WHERE id = (SELECT id
             FROM reviews WHERE batch = ?1 AND submitted_at IS NULL) RETURNING id",
            params![review.batch, review.summary, now()],
            |row| row.get(0),
        )
        .optional()
        .map_err(failed)?;
    if let Some(id) = opened {
        return Ok(id);
    }
    transaction
        .execute(
            "INSERT INTO reviews (batch, summary, submitted_at, delivery)
             VALUES (?1, ?2, ?3, 'pending')",
            params![review.batch, review.summary, now()],
        )
        .map_err(failed)?;
    Ok(transaction.last_insert_rowid())
}

/// `review`'s first call, `batch` just added: marks it awaited, so no
/// review of it is delivered as an issue, and opens its review, not yet
/// submitted, which a timeout can name.
pub fn open_awaited(process: &Process, batch: i64) -> Result<Answer, Refusal> {
    let mut store = open(process)?;
    let transaction = locked(&mut store)?;
    transaction
        .execute("UPDATE batches SET awaited = 1 WHERE id = ?1", [batch])
        .map_err(failed)?;
    transaction
        .execute(
            "INSERT INTO reviews (batch, summary, delivery) VALUES (?1, '', 'pending')",
            [batch],
        )
        .map_err(failed)?;
    let waiting = transaction.last_insert_rowid();
    transaction.commit().map_err(failed)?;
    Ok(Answer::Waiting(Waiting { waiting, batch }))
}

/// `review`'s wait: `review` not yet submitted, waiting still; once it is,
/// its unread comments, as `feedback` prints them and marks them read.
pub fn awaited(process: &Process, review: i64) -> Result<Answer, Refusal> {
    let row: Option<(Option<i64>, Option<i64>)> = open(process)?
        .connection()
        .query_row(
            "SELECT submitted_at, batch FROM reviews WHERE id = ?1",
            [review],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(failed)?;
    match row {
        None => Ok(Answer::refused(vec![Fault::not_found(&format!(
            "review {review}"
        ))])),
        // The store holds an awaited review to a batch.
        Some((None, Some(batch))) => Ok(Answer::Waiting(Waiting {
            waiting: review,
            batch,
        })),
        Some(_) => feedback(process, Some(review)),
    }
}

/// `feedback`: the unread comments of `review`, or of every review, the
/// first first, marked read in the transaction that reads them.
pub fn feedback(process: &Process, review: Option<i64>) -> Result<Answer, Refusal> {
    let mut store = open(process)?;
    let transaction = locked(&mut store)?;
    if let Some(review) = review
        && !exists(&transaction, "SELECT 1 FROM reviews WHERE id = ?1", review)?
    {
        let fault = Fault::not_found(&format!("review {review}"));
        return Ok(Answer::refused(vec![fault]));
    }
    let feedback = {
        let mut statement = transaction
            .prepare(
                "SELECT c.id, c.review, p.origin, i.path, v.seq, c.x, c.y, c.width, c.height,
                        c.text, vd.verdict, r.summary
                 FROM comments c JOIN reviews r ON r.id = c.review
                 JOIN versions v ON v.id = c.version JOIN images i ON i.id = v.image
                 JOIN projects p ON p.id = i.project
                 LEFT JOIN verdicts vd ON vd.review = c.review AND vd.version = c.version
                 WHERE c.state = 'unread' AND (?1 IS NULL OR c.review = ?1) ORDER BY c.id",
            )
            .map_err(failed)?;
        let rows = statement
            .query_map([review], |row| {
                let verdict: Option<String> = row.get(10)?;
                Ok(Unread {
                    id: row.get(0)?,
                    review: row.get(1)?,
                    project: row.get(2)?,
                    path: row.get(3)?,
                    version: row.get(4)?,
                    geometry: geometry_at(row, 5)?,
                    text: row.get(9)?,
                    verdict: verdict.as_deref().and_then(Verdict::parse),
                    summary: row.get(11)?,
                })
            })
            .map_err(failed)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(failed)?
    };
    transaction
        .execute(
            "UPDATE comments SET state = 'read'
             WHERE state = 'unread' AND (?1 IS NULL OR review = ?1)",
            [review],
        )
        .map_err(failed)?;
    transaction.commit().map_err(failed)?;
    Ok(Answer::Feedback { feedback })
}

/// `done`: comment `id` marked done, with the agent's `note`.
pub fn done(process: &Process, id: i64, note: Option<String>) -> Result<Answer, Refusal> {
    let mut store = open(process)?;
    let changed = store
        .connection()
        .execute(
            "UPDATE comments SET state = 'done', note = ?2 WHERE id = ?1",
            params![id, note],
        )
        .map_err(failed)?;
    if changed == 0 {
        let fault = Fault::not_found(&format!("comment {id}"));
        return Ok(Answer::refused(vec![fault]));
    }
    Ok(Answer::Marked(Marked {
        id,
        state: State::Done,
        note,
    }))
}

/// The geometry of a comment whose columns `x`, `y`, `width` and
/// `height` are `row`'s from `at` on; an error when they hold none.
pub(crate) fn geometry_at(row: &rusqlite::Row<'_>, at: usize) -> rusqlite::Result<Geometry> {
    let size: (Option<i64>, Option<i64>) = (row.get(at + 2)?, row.get(at + 3)?);
    let geometry = Geometry::of(row.get(at)?, row.get(at + 1)?, size.0.zip(size.1));
    geometry.ok_or_else(|| {
        let message = String::from("a comment's geometry");
        rusqlite::Error::InvalidColumnType(at, message, rusqlite::types::Type::Integer)
    })
}

/// A write's transaction: it takes the lock before it reads.
fn locked(store: &mut Store) -> Result<Transaction<'_>, Refusal> {
    store
        .connection()
        .transaction_with_behavior(Immediate)
        .map_err(failed)
}

/// Whether `query`, of the one parameter `id`, finds a row.
fn exists(transaction: &Transaction<'_>, query: &str, id: i64) -> Result<bool, Refusal> {
    let found: Option<i64> = transaction
        .query_row(query, [id], |row| row.get(0))
        .optional()
        .map_err(failed)?;
    Ok(found.is_some())
}
