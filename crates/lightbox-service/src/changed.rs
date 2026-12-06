//! The changes of lightbox's writes: each thing a write touches read as
//! `lightbox_core::changed` holds it, before and after, in the write's
//! transaction, and the change appended there when they differ.

use agent_cli_runtime::Refusal;
use agent_cli_runtime::changes::Edit;
use lightbox_core::changed::{Batch, Comment, Judgement, Review, Thing, Version};
use rusqlite::{Connection, OptionalExtension};
use schemars::JsonSchema;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::failed;

/// A thing a write reads from its row, by its id: the query answers the
/// row as one JSON object, its fields the thing's.
pub trait Row: Thing + Serialize + DeserializeOwned + JsonSchema + PartialEq {
    /// The query, of the one parameter `?1`, the thing's id.
    const QUERY: &'static str;
}

impl Row for Batch {
    const QUERY: &'static str = "SELECT json_object('id', b.id, 'project', p.origin,
            'worktree', b.worktree, 'branch', b.branch, 'commit', b.commit_sha,
            'submitter', b.submitter, 'created_at', b.created_at,
            'awaited', json(iif(b.awaited, 'true', 'false')))
         FROM batches b JOIN projects p ON p.id = (SELECT i.project FROM batch_images bi
             JOIN images i ON i.id = bi.image WHERE bi.batch = b.id LIMIT 1)
         WHERE b.id = ?1";
}

impl Row for Version {
    const QUERY: &'static str = "SELECT json_object('id', v.id, 'image', i.id,
            'project', p.origin, 'path', i.path, 'seq', v.seq, 'sha256', v.sha256,
            'width', v.width, 'height', v.height)
         FROM versions v JOIN images i ON i.id = v.image JOIN projects p ON p.id = i.project
         WHERE v.id = ?1";
}

impl Row for Review {
    const QUERY: &'static str = "SELECT json_object('id', id, 'batch', batch,
            'summary', summary, 'submitted_at', submitted_at, 'delivery', delivery,
            'issue', issue, 'reason', reason, 'summary_state', summary_state,
            'summary_note', summary_note)
         FROM reviews WHERE id = ?1";
}

impl Row for Comment {
    const QUERY: &'static str = "SELECT json_object('id', id, 'review', review,
            'version', version, 'x', x, 'y', y, 'width', width, 'height', height,
            'text', text, 'state', state, 'note', note)
         FROM comments WHERE id = ?1";
}

/// Thing `id` of kind `T`, as the store holds it now; none when it holds
/// none.
pub fn read<T: Row>(connection: &Connection, id: i64) -> Result<Option<T>, Refusal> {
    let row: Option<String> = connection
        .query_row(T::QUERY, [id], |row| row.get(0))
        .optional()
        .map_err(failed)?;
    row.map(|json| {
        serde_json::from_str(&json).map_err(|error| Refusal::Store {
            message: format!("a {} the store holds does not read: {error}", T::KIND),
        })
    })
    .transpose()
}

/// The change of a thing from `from` to `to`, none for one created or
/// deleted; none when the write left it as it was.
pub fn edit<T: Thing + Serialize + JsonSchema + PartialEq>(
    from: Option<&T>,
    to: Option<&T>,
) -> Result<Option<Edit>, Refusal> {
    if from == to {
        return Ok(None);
    }
    let Some(id) = to.or(from).map(Thing::id) else {
        return Ok(None);
    };
    Edit::of(T::KIND, id, from, to).map(Some)
}

/// A thing read before a write, to be read again after it: the change it
/// made, if any, once [`Tracked::after`] reads it.
pub struct Tracked<T> {
    id: i64,
    before: Option<T>,
}

impl<T: Row> Tracked<T> {
    /// Thing `id` as the store holds it before the write.
    pub fn before(connection: &Connection, id: i64) -> Result<Tracked<T>, Refusal> {
        Ok(Tracked {
            id,
            before: read(connection, id)?,
        })
    }

    /// The thing as the write left it, against what it was: its change,
    /// if the write made one.
    pub fn after(self, connection: &Connection) -> Result<Option<Edit>, Refusal> {
        let after = read::<T>(connection, self.id)?;
        edit(self.before.as_ref(), after.as_ref())
    }
}

/// A thing a write created: its change, from nothing.
pub fn created<T: Row>(connection: &Connection, id: i64) -> Result<Option<Edit>, Refusal> {
    Tracked::<T> { id, before: None }.after(connection)
}

/// The verdict review `review` gave version `version`, created: a verdict
/// is named by both, so it reads apart.
pub fn judged(
    review: i64,
    version: i64,
    verdict: lightbox_core::Verdict,
) -> Result<Option<Edit>, Refusal> {
    let judgement = Judgement {
        review,
        version,
        verdict,
    };
    edit(None, Some(&judgement))
}
