//! The changes of lightbox's writes: each thing a write touches read as
//! `lightbox_core::changed` holds it, before and after, in the write's
//! transaction, and the change appended there when they differ.

use agent_cli_runtime::Refusal;
use agent_cli_runtime::changes::Edit;
use lightbox_core::changed::{
    Batch, Comment, Look, Review, Settings, Text, TextJudgement, Version,
};
use rusqlite::{Connection, OptionalExtension};
use schemars::JsonSchema;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::failed;

/// A thing a write reads from its row, by its id: the query answers the
/// row as one JSON object, its fields the thing's.
pub trait Row: Serialize + DeserializeOwned + JsonSchema + PartialEq {
    /// Its kind, as its changes name it.
    const KIND: &'static str;
    /// The query, of the one parameter `?1`, the thing's id.
    const QUERY: &'static str;
}

impl Row for Batch {
    const KIND: &'static str = Batch::KIND;
    const QUERY: &'static str = "SELECT json_object('id', b.id, 'project', p.origin,
            'worktree', b.worktree, 'branch', b.branch, 'commit', b.commit_sha,
            'submitter', b.submitter, 'created_at', b.created_at,
            'awaited', json(iif(b.awaited, 'true', 'false')),
            'dirty', json(iif(b.dirty, 'true', 'false')),
            'landed', json(iif(b.landed, 'true', 'false')))
         FROM batches b JOIN projects p ON p.id = b.project
         WHERE b.id = ?1";
}

impl Row for Version {
    const KIND: &'static str = Version::KIND;
    const QUERY: &'static str = "SELECT json_object('id', v.id, 'image', i.id,
            'project', p.origin, 'path', i.path, 'seq', v.seq, 'sha256', v.sha256,
            'width', v.width, 'height', v.height, 'scale', v.scale,
            'texts', json(v.texts))
         FROM versions v JOIN images i ON i.id = v.image JOIN projects p ON p.id = i.project
         WHERE v.id = ?1";
}

impl Row for Review {
    const KIND: &'static str = Review::KIND;
    const QUERY: &'static str = "SELECT json_object('id', id, 'batch', batch,
            'summary', summary, 'submitted_at', submitted_at, 'delivery', delivery,
            'issue', issue, 'asked', asked, 'filing', filing, 'reason', reason, 'summary_state', summary_state,
            'summary_note', summary_note)
         FROM reviews WHERE id = ?1";
}

impl Row for Comment {
    const KIND: &'static str = Comment::KIND;
    const QUERY: &'static str = "SELECT json_object('id', id, 'review', review,
            'version', version, 'x', x, 'y', y, 'width', width, 'height', height,
            'text', text, 'state', state, 'note', note,
            'done_at', done_at, 'done_looks', done_looks)
         FROM comments WHERE id = ?1";
}

impl Row for Look {
    const KIND: &'static str = Look::KIND;
    const QUERY: &'static str = "SELECT json_object('image', image, 'count', count,
            'version', version, 'counted_at', counted_at, 'looked_at', looked_at)
         FROM looks WHERE image = ?1";
}

impl Row for Settings {
    const KIND: &'static str = Settings::KIND;
    const QUERY: &'static str = "SELECT json_object('id', id, 'languages', json(languages),
            'width', width, 'appearance', appearance, 'theme', theme,
            'desk_language', desk_language)
         FROM settings WHERE id = ?1";
}

impl Row for Text {
    const KIND: &'static str = Text::KIND;
    const QUERY: &'static str = "SELECT json_object('id', t.id, 'project', p.origin,
            'title', t.title, 'body', t.body, 'version', t.version,
            'worktree', t.worktree, 'branch', t.branch, 'commit', t.commit_sha,
            'submitter', t.submitter, 'created_at', t.created_at)
         FROM texts t JOIN projects p ON p.id = t.project WHERE t.id = ?1";
}

impl Row for TextJudgement {
    const KIND: &'static str = TextJudgement::KIND;
    const QUERY: &'static str = "SELECT json_object('text', text, 'review', review,
            'verdict', verdict, 'note', note, 'state', state, 'done_note', done_note)
         FROM text_verdicts WHERE text = ?1";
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

/// The change of thing `id` from `from` to `to`, none for one created or
/// deleted; none when the write left it as it was.
pub fn edit<T: Row>(id: i64, from: Option<&T>, to: Option<&T>) -> Result<Option<Edit>, Refusal> {
    if from == to {
        return Ok(None);
    }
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
        edit(self.id, self.before.as_ref(), after.as_ref())
    }
}

/// A thing a write created: its change, from nothing.
pub fn created<T: Row>(connection: &Connection, id: i64) -> Result<Option<Edit>, Refusal> {
    Tracked::<T> { id, before: None }.after(connection)
}

#[cfg(test)]
mod tests {
    use agent_cli_runtime::Refusal;
    use lightbox_core::changed::Look;
    use rusqlite::Connection;

    #[test]
    fn a_row_that_does_not_read_as_its_kind_is_refused_naming_the_kind() {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE looks (image INTEGER, count, version INTEGER,
                     counted_at INTEGER, looked_at INTEGER);
                 INSERT INTO looks VALUES (1, 2, 3, 4, 5), (6, 'many', 3, 4, 5);",
            )
            .unwrap();
        let look = super::read::<Look>(&connection, 1).unwrap().unwrap();
        assert_eq!(look.count, 2);
        let refusal = super::read::<Look>(&connection, 6).unwrap_err();
        let Refusal::Store { message } = refusal else {
            panic!("not refused as the store's: {refusal:?}");
        };
        assert!(
            message.starts_with("a look the store holds does not read: invalid type"),
            "{message}"
        );
    }
}
