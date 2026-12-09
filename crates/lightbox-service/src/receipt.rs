//! A submitted review's receipt: what the store holds of it, all an agent
//! reads, and the issue it was filed as or joined. It only reads: `feedback` alone
//! marks a comment read.

use agent_cli_runtime::Refusal;
use lightbox_core::delivery::{comment, issue};
use lightbox_core::view::{Receipt, ReceiptImage, ReceiptText};
use lightbox_core::{Delivery, State, Verdict};
use rusqlite::{Connection, params};

use crate::browse::{comments, open, reviews, state_at, titled};
use crate::review::text_verdict_at;
use crate::{Process, delivery, failed};

/// Submitted review `id`'s receipt; none when the store holds no such
/// review.
pub fn receipt(process: &Process, id: i64) -> Result<Option<Receipt>, Refusal> {
    let mut store = open(process)?;
    let connection = store.connection();
    let Some(review) = reviews(connection, "r.id = ?1", [id])?.pop() else {
        return Ok(None);
    };
    let (filed, comment) = match &review.delivery {
        Delivery::Delivered { joined: true, .. } => (None, Some(comment(id))),
        Delivery::Delivered { issue: Some(_), .. } => {
            let project = delivery::read(connection, id)?.and_then(|read| read.project);
            (Some(issue(id, &project.unwrap_or_default())), None)
        }
        _ => (None, None),
    };
    let (batch, summary_state, summary_note): (Option<i64>, State, Option<String>) = connection
        .query_row(
            "SELECT batch, summary_state, summary_note FROM reviews WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, state_at(row, 1)?, row.get(2)?)),
        )
        .map_err(failed)?;
    Ok(Some(Receipt {
        review,
        batch,
        summary_state,
        summary_note,
        filed,
        comment,
        images: images(connection, id)?,
        texts: texts(connection, id)?,
    }))
}

/// Each version review `id` judged or commented on, by path.
fn images(connection: &Connection, id: i64) -> Result<Vec<ReceiptImage>, Refusal> {
    let mut statement = connection
        .prepare(
            "SELECT i.id, i.path, v.seq, v.sha256, v.width, v.height, vd.verdict
             FROM versions v JOIN images i ON i.id = v.image
             LEFT JOIN verdicts vd ON vd.review = ?1 AND vd.version = v.id
             WHERE vd.verdict IS NOT NULL
             OR v.id IN (SELECT version FROM comments WHERE review = ?1)
             ORDER BY i.path, v.seq",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map([id], |row| {
            let verdict: Option<String> = row.get(6)?;
            Ok(ReceiptImage {
                image: row.get(0)?,
                path: row.get(1)?,
                title: String::new(),
                version: row.get(2)?,
                sha256: row.get(3)?,
                width: row.get(4)?,
                height: row.get(5)?,
                verdict: verdict.as_deref().and_then(Verdict::parse),
                comments: Vec::new(),
            })
        })
        .map_err(failed)?;
    let mut images: Vec<ReceiptImage> = rows.collect::<Result<_, _>>().map_err(failed)?;
    for image in &mut images {
        image.title = titled(connection, image.image, &image.path)?;
        image.comments = comments(
            connection,
            "c.review = ?1 AND v.image = ?2 AND v.seq = ?3",
            params![id, image.image, image.version],
        )?;
    }
    Ok(images)
}

/// Each text item review `id` judged, the first first.
fn texts(connection: &Connection, id: i64) -> Result<Vec<ReceiptText>, Refusal> {
    let mut statement = connection
        .prepare(
            "SELECT t.id, t.title, tv.verdict, tv.note, tv.state, tv.done_note
             FROM text_verdicts tv JOIN texts t ON t.id = tv.text
             WHERE tv.review = ?1 ORDER BY t.id",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map([id], |row| {
            Ok(ReceiptText {
                text: row.get(0)?,
                title: row.get(1)?,
                verdict: text_verdict_at(row, 2)?,
                note: row.get(3)?,
                state: state_at(row, 4)?,
                done_note: row.get(5)?,
            })
        })
        .map_err(failed)?;
    rows.collect::<Result<_, _>>().map_err(failed)
}
