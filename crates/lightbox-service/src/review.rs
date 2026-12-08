//! What the store does with reviews: `submit` keeps one the person made
//! and delivers it, `feedback` prints the unread comments and summaries and marks them
//! read, and `done` marks one done with the agent's note.

use agent_cli_runtime::Refusal;
use agent_cli_runtime::changes::{Edit, Log};
use agent_cli_runtime::db::Store;
use lightbox_core::changed::{Batch, Comment, Judgement, Review as ReviewRow, TextJudgement};
use lightbox_core::review::{faults, inside};
use lightbox_core::{
    Answer, Delivery, Doable, Fault, Geometry, Marked, MarkedSummary, MarkedText, Review, State,
    Submitted, Summary, TextRead, TextVerdict, Undone, Unread, Verdict, Waiting,
};
use rusqlite::TransactionBehavior::Immediate;
use rusqlite::{OptionalExtension, Transaction, params};

use crate::browse::open;
use crate::changed::{self, Tracked};
use crate::delivery::{self, deliver};
use crate::{Process, blobs, failed, io, now};

/// `submit`: `review` checked whole, then its row, its verdicts and its
/// comments written in one transaction, with their changes.
pub fn submit(process: &Process, review: Review) -> Result<Answer, Refusal> {
    let mut faults = faults(&review);
    if !faults.is_empty() {
        return Ok(Answer::refused(faults));
    }
    let mut store = open(process)?;
    let mut transaction = locked(&mut store)?;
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
    // Each text item there, and judged by no review before (ADR 0013).
    for judged in &review.texts {
        let text = judged.text;
        if !exists(&transaction, "SELECT 1 FROM texts WHERE id = ?1", text)? {
            faults.push(Fault::not_found(&format!("text {text}")));
        } else if exists(
            &transaction,
            "SELECT 1 FROM text_verdicts WHERE text = ?1",
            text,
        )? {
            let message = format!("text {text} was judged by a review before");
            faults.push(Fault::bad_review(message));
        }
    }
    if !faults.is_empty() {
        return Ok(Answer::refused(faults));
    }
    let (id, opened) = written(&transaction, review.batch, &review.summary, Some(now()))?;
    let mut edits: Vec<Edit> = opened.into_iter().collect();
    let mut comments = Vec::new();
    for (judged, version) in review.images.iter().zip(versions) {
        if let Some(verdict) = judged.verdict {
            transaction
                .execute(
                    "INSERT INTO verdicts (review, version, verdict) VALUES (?1, ?2, ?3)",
                    params![id, version, verdict.as_str()],
                )
                .map_err(failed)?;
            let judgement = Judgement {
                review: id,
                version,
                verdict,
                done_at: None,
                done_looks: None,
            };
            edits.push(verdict_changed(None, Some(&judgement))?);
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
            let comment = transaction.last_insert_rowid();
            edits.extend(changed::created::<Comment>(&transaction, comment)?);
            comments.push(comment);
        }
    }
    for judged in &review.texts {
        transaction
            .execute(
                "INSERT INTO text_verdicts (text, review, verdict, note) VALUES (?1, ?2, ?3, ?4)",
                params![judged.text, id, judged.verdict.as_str(), judged.note.trim()],
            )
            .map_err(failed)?;
        edits.extend(changed::created::<TextJudgement>(
            &transaction,
            judged.text,
        )?);
    }
    transaction.append(&edits)?;
    transaction.commit().map_err(failed)?;
    // Delivered once it is in the store, outside its lock: the issue is
    // filed by another process.
    let delivered = deliver(process, id)?;
    let delivery = delivered.map_or(Delivery::Pending, |d| d.delivery);
    Ok(Answer::Submitted(Submitted {
        review: id,
        comments,
        delivery,
    }))
}

/// `undo`: each pass of submitted review `review`, which only passes, taken
/// back with its change: its versions wait again, or have the verdict they
/// had before. The review stays, holding none, so its id is never
/// another's.
pub fn undo(process: &Process, review: i64) -> Result<Answer, Refusal> {
    let mut store = open(process)?;
    let mut transaction = locked(&mut store)?;
    let fault = match delivery::read(&transaction, review)? {
        None => Some(Fault::not_found(&format!("submitted review {review}"))),
        Some(read) if read.was != Delivery::NothingToActOn => Some(Fault::not_undoable(review)),
        Some(_) => None,
    };
    if let Some(fault) = fault {
        return Ok(Answer::refused(vec![fault]));
    }
    let mut edits = Vec::new();
    {
        let mut statement = transaction
            .prepare("DELETE FROM verdicts WHERE review = ?1 RETURNING version")
            .map_err(failed)?;
        let mut rows = statement.query([review]).map_err(failed)?;
        while let Some(row) = rows.next().map_err(failed)? {
            let judgement = Judgement {
                review,
                version: row.get(0).map_err(failed)?,
                verdict: Verdict::Pass,
                done_at: None,
                done_looks: None,
            };
            edits.push(verdict_changed(Some(&judgement), None)?);
        }
    }
    transaction.append(&edits)?;
    transaction.commit().map_err(failed)?;
    Ok(Answer::Undone(Undone {
        undone: review,
        passes: edits.len(),
    }))
}

/// The change of a version's verdict in one review from `from` to `to`, none
/// for one given, or taken back.
fn verdict_changed(from: Option<&Judgement>, to: Option<&Judgement>) -> Result<Edit, Refusal> {
    let named = (from.or(to)).map(|one| format!("{}:{}", one.review, one.version));
    Edit::of(Judgement::KIND, named.unwrap_or_default(), from, to)
}

/// The review of `batch`, written in `transaction`: its row a `lightbox
/// review` opened, if still unsubmitted, else a new one; submitted at
/// `submitted_at`, or, with none, opened for an agent to wait on. Its id,
/// and its change. Where it goes is `deliver`'s, from its batch.
fn written(
    transaction: &Transaction<'_>,
    batch: Option<i64>,
    summary: &str,
    submitted_at: Option<i64>,
) -> Result<(i64, Option<Edit>), Refusal> {
    let opened: Option<i64> = transaction
        .query_row(
            "SELECT id FROM reviews WHERE batch = ?1 AND submitted_at IS NULL",
            [batch],
            |row| row.get(0),
        )
        .optional()
        .map_err(failed)?;
    let before = match opened {
        Some(opened) => changed::read::<ReviewRow>(transaction, opened)?,
        None => None,
    };
    let id: i64 = transaction
        .query_row(
            "INSERT INTO reviews (id, batch, summary, submitted_at, delivery)
             VALUES (?4, ?1, ?2, ?3, 'pending')
             ON CONFLICT (id) DO UPDATE SET summary = ?2, submitted_at = ?3 RETURNING id",
            params![batch, summary, submitted_at, opened],
            |row| row.get(0),
        )
        .map_err(failed)?;
    let after = changed::read(transaction, id)?;
    Ok((id, changed::edit(id, before.as_ref(), after.as_ref())?))
}

/// `review`'s first call, `batch` just added: marks it awaited, so no
/// review of it is delivered as an issue, and opens its review, not yet
/// submitted, which a timeout can name. Both changes are appended.
pub fn open_awaited(process: &Process, batch: i64) -> Result<Answer, Refusal> {
    let mut store = open(process)?;
    let mut transaction = locked(&mut store)?;
    let awaited = Tracked::<Batch>::before(&transaction, batch)?;
    transaction
        .execute("UPDATE batches SET awaited = 1 WHERE id = ?1", [batch])
        .map_err(failed)?;
    let mut edits: Vec<Edit> = awaited.after(&transaction)?.into_iter().collect();
    let (waiting, opened) = written(&transaction, Some(batch), "", None)?;
    edits.extend(opened);
    transaction.append(&edits)?;
    transaction.commit().map_err(failed)?;
    Ok(Answer::Waiting(Waiting { waiting, batch }))
}

/// `review`'s wait: `review` not yet submitted, waiting still; once it is,
/// its unread comments and summary, as `feedback` prints them and marks
/// them read.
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
/// first first, and each submitted review's unread summary that says
/// anything, marked read in the transaction that reads them, each
/// comment's and summary's change with them.
pub fn feedback(process: &Process, review: Option<i64>) -> Result<Answer, Refusal> {
    let mut store = open(process)?;
    let mut transaction = locked(&mut store)?;
    if let Some(review) = review
        && !exists(&transaction, "SELECT 1 FROM reviews WHERE id = ?1", review)?
    {
        let fault = Fault::not_found(&format!("review {review}"));
        return Ok(Answer::refused(vec![fault]));
    }
    let blobs = blobs(process)?;
    let blobs = std::path::absolute(&blobs).map_err(|error| io(&blobs, &error))?;
    let feedback = {
        let mut statement = transaction
            .prepare(
                "SELECT c.id, c.review, p.origin, i.path, v.seq, c.x, c.y, c.width, c.height,
                        c.text, vd.verdict, v.sha256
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
                let sha256: String = row.get(11)?;
                Ok(Unread {
                    id: row.get(0)?,
                    review: row.get(1)?,
                    project: row.get(2)?,
                    path: row.get(3)?,
                    version: row.get(4)?,
                    file: blobs.join(sha256).display().to_string(),
                    geometry: geometry_at(row, 5)?,
                    text: row.get(9)?,
                    verdict: verdict.as_deref().and_then(Verdict::parse),
                })
            })
            .map_err(failed)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(failed)?
    };
    let mut comments_read = Vec::new();
    for unread in &feedback {
        comments_read.push(Tracked::<Comment>::before(&transaction, unread.id)?);
    }
    let summarized: Vec<i64> = {
        let mut statement = transaction
            .prepare(
                "SELECT id FROM reviews WHERE summary_state = 'unread'
                 AND submitted_at IS NOT NULL AND (?1 IS NULL OR id = ?1)",
            )
            .map_err(failed)?;
        let rows = statement
            .query_map([review], |row| row.get(0))
            .map_err(failed)?;
        rows.collect::<Result<_, _>>().map_err(failed)?
    };
    let mut summaries_read = Vec::new();
    for id in summarized {
        summaries_read.push(Tracked::<ReviewRow>::before(&transaction, id)?);
    }
    transaction
        .execute(
            "UPDATE comments SET state = 'read'
             WHERE state = 'unread' AND (?1 IS NULL OR review = ?1)",
            [review],
        )
        .map_err(failed)?;
    // Each submitted review's unread summary, marked read; an empty one is
    // not printed, as nothing is there to act on.
    let mut summaries = {
        let mut statement = transaction
            .prepare(
                "UPDATE reviews SET summary_state = 'read' WHERE summary_state = 'unread'
                 AND submitted_at IS NOT NULL AND (?1 IS NULL OR id = ?1) RETURNING id, summary",
            )
            .map_err(failed)?;
        let rows = statement
            .query_map([review], |row| {
                Ok(Summary {
                    review: row.get(0)?,
                    summary: row.get(1)?,
                })
            })
            .map_err(failed)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(failed)?
    };
    summaries.retain(|said| !said.summary.trim().is_empty());
    summaries.sort_by_key(|said| said.review);
    let (texts, texts_read) = texts_read(&transaction, review)?;
    let mut edits = Vec::new();
    for text in texts_read {
        edits.extend(text.after(&transaction)?);
    }
    for comment in comments_read {
        edits.extend(comment.after(&transaction)?);
    }
    for summary in summaries_read {
        edits.extend(summary.after(&transaction)?);
    }
    transaction.append(&edits)?;
    transaction.commit().map_err(failed)?;
    Ok(Answer::Feedback {
        feedback,
        summaries,
        texts,
    })
}

/// The unread text verdicts of `review`, or of every review, the first
/// item first, marked read in `transaction`; each one's change to read
/// after.
fn texts_read(
    transaction: &Transaction<'_>,
    review: Option<i64>,
) -> Result<(Vec<TextRead>, Vec<Tracked<TextJudgement>>), Refusal> {
    let texts = {
        let mut statement = transaction
            .prepare(
                "SELECT tv.text, tv.review, p.origin, t.title, tv.verdict, tv.note
                 FROM text_verdicts tv JOIN texts t ON t.id = tv.text
                 JOIN projects p ON p.id = t.project
                 WHERE tv.state = 'unread' AND (?1 IS NULL OR tv.review = ?1) ORDER BY tv.text",
            )
            .map_err(failed)?;
        let rows = statement
            .query_map([review], |row| {
                Ok(TextRead {
                    text: row.get(0)?,
                    review: row.get(1)?,
                    project: row.get(2)?,
                    title: row.get(3)?,
                    verdict: text_verdict_at(row, 4)?,
                    note: row.get(5)?,
                })
            })
            .map_err(failed)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(failed)?
    };
    let mut tracked = Vec::new();
    for text in &texts {
        tracked.push(Tracked::<TextJudgement>::before(transaction, text.text)?);
    }
    transaction
        .execute(
            "UPDATE text_verdicts SET state = 'read'
             WHERE state = 'unread' AND (?1 IS NULL OR review = ?1)",
            [review],
        )
        .map_err(failed)?;
    Ok((texts, tracked))
}

/// `done`: the comment, the submitted review's summary, or the text
/// item's verdict `done` names marked done, with the agent's `note`, and
/// its change appended unless it was so already.
pub fn done(process: &Process, done: Doable, note: Option<String>) -> Result<Answer, Refusal> {
    let mut store = open(process)?;
    let mut transaction = locked(&mut store)?;
    let state = State::Done;
    let mut edits = Vec::new();
    if let Doable::Summary(review) = done {
        edits = verdicts_done(&transaction, review)?;
    }
    let (marked, answer) = match done {
        Doable::Comment(id) => (
            marked::<Comment>(
                &transaction,
                id,
                "UPDATE comments SET state = 'done', note = ?2,
                     done_at = iif(state = 'done', done_at, unixepoch()),
                     done_looks = iif(state = 'done', done_looks, (
                         SELECT coalesce(max(l.count), 0) FROM versions v
                         JOIN looks l ON l.image = v.image WHERE v.id = comments.version))
                 WHERE id = ?1",
                &note,
            )?,
            Answer::Marked(Marked { id, state, note }),
        ),
        Doable::Summary(review) => (
            marked::<ReviewRow>(
                &transaction,
                review,
                "UPDATE reviews SET summary_state = 'done', summary_note = ?2
                 WHERE id = ?1 AND submitted_at IS NOT NULL",
                &note,
            )?,
            Answer::MarkedSummary(MarkedSummary {
                review,
                state,
                note,
            }),
        ),
        Doable::Text(text) => (
            marked::<TextJudgement>(
                &transaction,
                text,
                "UPDATE text_verdicts SET state = 'done', done_note = ?2 WHERE text = ?1",
                &note,
            )?,
            Answer::MarkedText(MarkedText { text, state, note }),
        ),
    };
    let Some(edit) = marked else {
        let named = match done {
            Doable::Comment(id) => format!("comment {id}"),
            Doable::Summary(id) => format!("submitted review {id}"),
            Doable::Text(id) => format!("judged text {id}"),
        };
        return Ok(Answer::refused(vec![Fault::not_found(&named)]));
    };
    edits.extend(edit);
    transaction.append(&edits)?;
    transaction.commit().map_err(failed)?;
    Ok(answer)
}

/// Each `needs_change` of `review` with no comment beside it marked done in
/// `transaction` with the review's summary, unless that was done before;
/// their changes.
fn verdicts_done(transaction: &Transaction<'_>, review: i64) -> Result<Vec<Edit>, Refusal> {
    let mut statement = transaction
        .prepare(
            "UPDATE verdicts SET done_at = unixepoch(), done_looks = (
                 SELECT coalesce(max(l.count), 0) FROM versions v
                 JOIN looks l ON l.image = v.image WHERE v.id = verdicts.version)
             WHERE review = ?1 AND verdict = 'needs_change' AND done_at IS NULL
             AND NOT EXISTS (SELECT 1 FROM comments c
                 WHERE c.review = verdicts.review AND c.version = verdicts.version)
             AND EXISTS (SELECT 1 FROM reviews r WHERE r.id = verdicts.review
                 AND r.submitted_at IS NOT NULL AND r.summary_state != 'done')
             RETURNING version, done_at, done_looks",
        )
        .map_err(failed)?;
    let mut rows = statement.query([review]).map_err(failed)?;
    let mut edits = Vec::new();
    while let Some(row) = rows.next().map_err(failed)? {
        let to = Judgement {
            review,
            version: row.get(0).map_err(failed)?,
            verdict: Verdict::NeedsChange,
            done_at: row.get(1).map_err(failed)?,
            done_looks: row.get(2).map_err(failed)?,
        };
        let from = Judgement {
            done_at: None,
            done_looks: None,
            ..to.clone()
        };
        edits.push(verdict_changed(Some(&from), Some(&to))?);
    }
    Ok(edits)
}

/// Thing `id` of kind `T` marked done by `update`, of the parameters `id`
/// and `note`: its change, if the update made one; none when it found no
/// row to mark.
fn marked<T: changed::Row>(
    transaction: &Transaction<'_>,
    id: i64,
    update: &str,
    note: &Option<String>,
) -> Result<Option<Option<Edit>>, Refusal> {
    let before = Tracked::<T>::before(transaction, id)?;
    let rows = transaction
        .execute(update, params![id, note])
        .map_err(failed)?;
    if rows == 0 {
        return Ok(None);
    }
    before.after(transaction).map(Some)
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

/// The verdict on a text item `row` holds in `column`; an error for none
/// the store writes.
pub(crate) fn text_verdict_at(
    row: &rusqlite::Row<'_>,
    column: usize,
) -> rusqlite::Result<TextVerdict> {
    let verdict: String = row.get(column)?;
    TextVerdict::parse(&verdict).ok_or_else(|| {
        let message = format!("a text item's verdict, `{verdict}`");
        rusqlite::Error::InvalidColumnType(column, message, rusqlite::types::Type::Text)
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
