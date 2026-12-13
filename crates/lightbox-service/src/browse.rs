//! What the desk, and the commands that answer what it shows, read of the
//! store: the projects, a batch's images, an image's versions and what lies
//! behind one, the reviews, and a blob. Each answers none when what it was
//! asked for is not there.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub mod deleted;

use agent_cli_runtime::Refusal;
use agent_cli_runtime::db::Store;
use lightbox_core::card::title;
use lightbox_core::changed::Look;
use lightbox_core::described::since;
use lightbox_core::desk::short;
use lightbox_core::view::{
    self, Comment, Compared, FlowShown, Latest, Past, Picture, Project, ReviewRow, ScreenState,
    Shown, StepShown, Variant, Version, commons,
};
use lightbox_core::{BINARY, Change, Delivery, Flow, STEPS, State, Step, Verdict};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::look::said;
use crate::review::geometry_at;
use crate::{Process, blobs, changed, delivery, failed, io, variant_set};

/// The store, opened and migrated.
pub(crate) fn open(process: &Process) -> Result<Store, Refusal> {
    Store::open(BINARY, process.db.as_deref(), STEPS)
}

/// One image of a batch, as its row says: the image, its path, what the
/// batch did to it, the version it saw, its project, and what it shows.
pub(crate) struct Pictured {
    pub image: i64,
    pub path: String,
    pub outcome: Change,
    pub seq: i64,
    pub project: i64,
    pub shot: Option<(String, String, String)>,
}

/// Sets the pictures `state` is shown by, in its flow's variants `commons`
/// where it has them.
pub(crate) fn show(
    state: &mut ScreenState,
    commons: &[BTreeMap<String, String>],
    used: &BTreeMap<String, u32>,
    chosen: &[String],
) {
    let mut shown = view::shown(&state.variants, commons, used, chosen).into_iter();
    state.representative = shown.next().unwrap_or(0);
    state.beside = shown.collect();
}

/// Each of batch `id`'s `rows` in its variant, ordered by the variant.
fn variants(
    connection: &Connection,
    id: i64,
    rows: Vec<(String, Pictured)>,
) -> Result<Vec<Variant>, Refusal> {
    let mut variants = Vec::new();
    for (variant, row) in rows {
        let variant = variant_set(&variant, id, &row.path)?;
        if let Some(shown) = shown(connection, row)? {
            variants.push(Variant { variant, shown });
        }
    }
    ordered(&mut variants);
    Ok(variants)
}

/// Orders a state's `variants` as every view shows them: by variant, then
/// by path.
pub(crate) fn ordered(variants: &mut [Variant]) {
    variants.sort_by(|a, b| {
        a.variant
            .cmp(&b.variant)
            .then(a.shown.path.cmp(&b.shown.path))
    });
}

/// The flows batch `id` declared; none when its repo declared none.
pub(crate) fn declared(connection: &Connection, id: i64) -> Result<Vec<Flow>, Refusal> {
    let flows: Option<String> = connection
        .query_row("SELECT flows FROM batches WHERE id = ?1", [id], |row| {
            row.get(0)
        })
        .optional()
        .map_err(failed)?
        .flatten();
    let Some(flows) = flows else {
        return Ok(Vec::new());
    };
    serde_json::from_str(&flows).map_err(|error| Refusal::Store {
        message: format!("batch {id} recorded flows that do not parse: {error}"),
    })
}

/// What was found of a step's screen state, before its flow's variant
/// picks the picture shown.
pub(crate) enum Found {
    /// The batch rendered it.
    Rendered(ScreenState),
    /// Batch `.0`, the latest that rendered it, in each of its variants.
    Latest(i64, Vec<Variant>),
    /// No batch rendered it.
    Gap,
}

impl Found {
    fn variants(&self) -> &[Variant] {
        match self {
            Found::Rendered(state) => &state.variants,
            Found::Latest(_, variants) => variants,
            Found::Gap => &[],
        }
    }
}

/// `declared`, each step with its picture of what `find` finds of it, in
/// its flow's common variant where it has it, one for each language of
/// `chosen`.
pub(crate) fn shown_flows(
    declared: Vec<Flow>,
    used: &BTreeMap<String, u32>,
    chosen: &[String],
    mut find: impl FnMut(&Step) -> Result<Found, Refusal>,
) -> Result<Vec<FlowShown>, Refusal> {
    let mut flows = Vec::new();
    for flow in declared {
        let mut found = Vec::new();
        for step in flow.steps {
            found.push((find(&step)?, step));
        }
        let variants: Vec<&[Variant]> = found.iter().map(|(found, _)| found.variants()).collect();
        let commons = commons(&variants, used, chosen);
        let steps = found
            .into_iter()
            .map(|(found, step)| {
                let picture = match found {
                    Found::Rendered(mut state) => {
                        show(&mut state, &commons, used, chosen);
                        Picture::Rendered { rendered: state }
                    }
                    Found::Latest(batch, variants) => {
                        let shown = view::shown(&variants, &commons, used, chosen);
                        let mut shown = shown.iter().filter_map(|at| variants.get(*at)).cloned();
                        match shown.next() {
                            Some(variant) => Picture::Latest {
                                latest: Box::new(Latest {
                                    batch,
                                    variant,
                                    beside: shown.collect(),
                                }),
                            },
                            None => Picture::Gap,
                        }
                    }
                    Found::Gap => Picture::Gap,
                };
                StepShown {
                    step,
                    picture,
                    others: Vec::new(),
                }
            })
            .collect();
        let mut commons = commons.into_iter();
        flows.push(FlowShown {
            name: flow.name,
            description: flow.description,
            variant: commons.next(),
            beside: commons.collect(),
            steps,
        });
    }
    Ok(flows)
}

/// What of `step`'s screen state in project `project` the latest batch up to
/// batch `upto` rendered: each of its variants; a gap when none did.
fn latest(connection: &Connection, project: i64, step: &Step, upto: i64) -> Result<Found, Refusal> {
    let batch: Option<i64> = connection
        .query_row(
            "SELECT max(bi.batch) FROM batch_images bi JOIN images i ON i.id = bi.image
             WHERE i.project = ?1 AND bi.screen = ?2 AND bi.state = ?3
             AND bi.batch <= ?4",
            params![project, step.screen, step.state, upto],
            |row| row.get(0),
        )
        .map_err(failed)?;
    let Some(batch) = batch else {
        return Ok(Found::Gap);
    };
    let (mut states, _) = grouped(batch_images(connection, batch)?);
    let key = (step.screen.clone(), step.state.clone());
    let Some(rows) = states.remove(&key) else {
        return Ok(Found::Gap);
    };
    Ok(Found::Latest(batch, variants(connection, batch, rows)?))
}

/// Batch `id`'s images, by path.
pub(crate) fn batch_images(connection: &Connection, id: i64) -> Result<Vec<Pictured>, Refusal> {
    let mut statement = connection
        .prepare(
            "SELECT bi.image, i.path, bi.outcome, v.seq, i.project, bi.screen, bi.state,
                    bi.variants
             FROM batch_images bi JOIN images i ON i.id = bi.image
             JOIN versions v ON v.id = bi.version
             WHERE bi.batch = ?1 ORDER BY i.path",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map([id], |row| {
            let path: String = row.get(1)?;
            let screen: Option<String> = row.get(5)?;
            let state: Option<String> = row.get(6)?;
            let variants: Option<String> = row.get(7)?;
            Ok(Pictured {
                image: row.get(0)?,
                outcome: outcome_at(row, 2)?,
                seq: row.get(3)?,
                project: row.get(4)?,
                shot: screen
                    .zip(state)
                    .zip(variants)
                    .map(|((screen, state), variants)| (screen, state, variants)),
                path,
            })
        })
        .map_err(failed)?;
    rows.collect::<Result<_, _>>().map_err(failed)
}

/// The outcome in column `column` of `row`.
fn outcome_at(row: &Row<'_>, column: usize) -> rusqlite::Result<Change> {
    let outcome: String = row.get(column)?;
    Change::parse(&outcome).ok_or_else(|| {
        let message = format!("an image's outcome, `{outcome}`");
        rusqlite::Error::InvalidColumnType(column, message, rusqlite::types::Type::Text)
    })
}

/// `row`'s image at the version the batch saw, beside none; none when the
/// store holds no such version.
fn shown(connection: &Connection, row: Pictured) -> Result<Option<Shown>, Refusal> {
    let mut all = versions(connection, row.image)?.into_iter();
    let version = all.find(|version| version.seq == row.seq);
    Ok(version.map(|version| Shown {
        image: row.image,
        path: row.path,
        compared: Compared {
            version,
            baseline: None,
            difference: None,
        },
    }))
}

/// How many of project `id`'s images were rendered in each variant, by
/// its [`variant_key`](lightbox_core::shot::variant_key).
pub(crate) fn used(connection: &Connection, id: i64) -> Result<BTreeMap<String, u32>, Refusal> {
    let mut statement = connection
        .prepare(
            "SELECT bi.variants, count(DISTINCT bi.image) FROM batch_images bi
             JOIN images i ON i.id = bi.image
             WHERE i.project = ?1 AND bi.variants IS NOT NULL GROUP BY bi.variants",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map([id], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(failed)?;
    rows.collect::<Result<_, _>>().map_err(failed)
}

/// What lies behind version `seq` of image `id`, shown on the desk; none when
/// it has no such version.
pub fn past(process: &Process, id: i64, seq: i64) -> Result<Option<Past>, Refusal> {
    let mut store = open(process)?;
    let connection = store.connection();
    let mut versions = versions(connection, id)?;
    versions.retain(|version| version.seq <= seq);
    if versions.last().is_none_or(|last| last.seq != seq) {
        return Ok(None);
    }
    versions.reverse();
    let before = versions.iter().skip(1).map(|one| one.seq);
    let changes = before
        .map(|one| (one, since(&versions, seq, one)))
        .collect();
    let look = changed::read::<Look>(connection, id)?;
    Ok(Some(Past {
        image: id,
        versions,
        changes,
        said: said(connection, id, look.as_ref())?,
    }))
}

/// The reviews not delivered of project `project`, and those that name none,
/// the first first.
pub(crate) fn undelivered(
    connection: &Connection,
    project: &Project,
) -> Result<Vec<ReviewRow>, Refusal> {
    let mut all = Vec::new();
    for review in reviews(connection, "r.delivery = 'undelivered'", [])? {
        let of = delivery::read(connection, review.id)?.and_then(|read| read.project);
        if of.is_none_or(|of| of == project.project) {
            all.push(review);
        }
    }
    Ok(all)
}

/// What image `id`, at `path`, is called ([`title`]): by the screen and
/// state the latest manifest that named it said, and the flows declared
/// beside it.
pub(crate) fn titled(connection: &Connection, id: i64, path: &str) -> Result<String, Refusal> {
    let shows: Option<(i64, String, String)> = connection
        .prepare_cached(
            "SELECT batch, screen, state FROM batch_images
             WHERE image = ?1 AND screen IS NOT NULL AND state IS NOT NULL
             ORDER BY batch DESC LIMIT 1",
        )
        .and_then(|mut statement| {
            let row = |row: &Row<'_>| Ok((row.get(0)?, row.get(1)?, row.get(2)?));
            statement.query_row([id], row).optional()
        })
        .map_err(failed)?;
    let Some((batch, screen, state)) = shows else {
        return Ok(title(&[], None, path));
    };
    let flows = declared(connection, batch)?;
    Ok(title(&flows, Some((&screen, &state)), path))
}

/// The comments `filter` (an SQL condition on `c` and its version `v`, of
/// `values`) keeps, the first first.
pub(crate) fn comments(
    connection: &Connection,
    filter: &str,
    values: impl rusqlite::Params,
) -> Result<Vec<Comment>, Refusal> {
    let mut statement = connection
        .prepare(&format!(
            "SELECT c.id, c.review, v.seq, c.x, c.y, c.width, c.height, c.text, c.state, c.note
             FROM comments c JOIN versions v ON v.id = c.version
             WHERE {filter} ORDER BY c.id"
        ))
        .map_err(failed)?;
    let rows = statement
        .query_map(values, |row| {
            Ok(Comment {
                id: row.get(0)?,
                review: row.get(1)?,
                version: row.get(2)?,
                geometry: geometry_at(row, 3)?,
                text: row.get(7)?,
                state: state_at(row, 8)?,
                note: row.get(9)?,
            })
        })
        .map_err(failed)?;
    rows.collect::<Result<_, _>>().map_err(failed)
}

/// The state `row` holds in `column`: a comment's, a summary's or a text
/// verdict's; an error for none the store writes.
pub(crate) fn state_at(row: &Row<'_>, column: usize) -> rusqlite::Result<State> {
    let state: String = row.get(column)?;
    State::parse(&state).ok_or_else(|| {
        let message = format!("a state, `{state}`");
        rusqlite::Error::InvalidColumnType(column, message, rusqlite::types::Type::Text)
    })
}

/// The submitted reviews `filter` (an SQL condition on `r`, of `values`)
/// keeps, the first first, each with where it went: one a `lightbox review`
/// opened is listed once the person submits it.
pub(crate) fn reviews(
    connection: &Connection,
    filter: &str,
    values: impl rusqlite::Params,
) -> Result<Vec<ReviewRow>, Refusal> {
    let mut statement = connection
        .prepare(&format!(
            "SELECT r.id, r.summary, r.submitted_at, r.delivery, r.issue, r.reason,
                    r.asked IS NOT NULL
             FROM reviews r WHERE r.submitted_at IS NOT NULL AND ({filter}) ORDER BY r.id"
        ))
        .map_err(failed)?;
    let rows = statement
        .query_map(values, |row| {
            let state: String = row.get(3)?;
            let delivery =
                Delivery::of(&state, row.get(4)?, row.get(5)?, row.get(6)?).ok_or_else(|| {
                    let message = format!("a review's delivery, `{state}`");
                    rusqlite::Error::InvalidColumnType(3, message, rusqlite::types::Type::Text)
                })?;
            Ok(ReviewRow {
                id: row.get(0)?,
                summary: row.get(1)?,
                submitted_at: row.get(2)?,
                delivery,
            })
        })
        .map_err(failed)?;
    rows.collect::<Result<_, _>>().map_err(failed)
}

/// The bytes of the blob `sha256`: only one a version names.
pub fn blob(process: &Process, sha256: &str) -> Result<Option<Vec<u8>>, Refusal> {
    let file = blob_file(process, sha256)?;
    file.map(|file| bytes(&file)).transpose()
}

/// The file of the blob `sha256`: only one a version names.
pub(crate) fn blob_file(process: &Process, sha256: &str) -> Result<Option<PathBuf>, Refusal> {
    let mut store = open(process)?;
    let known: Option<i64> = store
        .connection()
        .query_row(
            "SELECT 1 FROM versions WHERE sha256 = ?1 LIMIT 1",
            [sha256],
            |row| row.get(0),
        )
        .optional()
        .map_err(failed)?;
    if known.is_none() {
        return Ok(None);
    }
    Ok(Some(blobs(process)?.join(sha256)))
}

/// The bytes of `file`, a blob's.
pub(crate) fn bytes(file: &Path) -> Result<Vec<u8>, Refusal> {
    std::fs::read(file).map_err(|error| io(file, &error))
}

/// Every project of the store, each with its short name ([`short`]).
pub(crate) fn listed(connection: &Connection) -> Result<Vec<(Project, String)>, Refusal> {
    let mut statement = connection
        .prepare("SELECT id, origin FROM projects")
        .map_err(failed)?;
    let rows = statement.query_map([], project_at).map_err(failed)?;
    let projects: Vec<Project> = rows.collect::<Result<_, _>>().map_err(failed)?;
    let origins: Vec<&str> = (projects.iter())
        .map(|project| project.project.as_str())
        .collect();
    let names = short(&origins);
    Ok(projects.into_iter().zip(names).collect())
}

/// The project whose origin is `origin`, by its id; none the store does not
/// hold.
pub(crate) fn project_id(connection: &Connection, origin: &str) -> Result<Option<i64>, Refusal> {
    connection
        .query_row(
            "SELECT id FROM projects WHERE origin = ?1",
            [origin],
            |row| row.get(0),
        )
        .optional()
        .map_err(failed)
}

/// Project `id`, none when there is none.
pub(crate) fn project(connection: &Connection, id: i64) -> Result<Option<Project>, Refusal> {
    connection
        .query_row(
            "SELECT id, origin FROM projects WHERE id = ?1",
            [id],
            |row| {
                Ok(Project {
                    id: row.get(0)?,
                    project: row.get(1)?,
                })
            },
        )
        .optional()
        .map_err(failed)
}

/// The project a row holds first: its id, then its origin.
fn project_at(row: &Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        id: row.get(0)?,
        project: row.get(1)?,
    })
}

/// A screen's state, and each of its pictures with its variant.
type States = BTreeMap<(String, String), Vec<(String, Pictured)>>;

/// `rows` split: those a manifest named, by screen and state; the others.
fn grouped(rows: Vec<Pictured>) -> (States, Vec<Pictured>) {
    let (mut states, mut others) = (States::new(), Vec::new());
    for mut row in rows {
        match row.shot.take() {
            Some((screen, state, variant)) => {
                states
                    .entry((screen, state))
                    .or_default()
                    .push((variant, row));
            }
            None => others.push(row),
        }
    }
    (states, others)
}

/// Image `id`'s versions, the first first, each with the batch that made
/// it and the version that batch measured it against.
pub(crate) fn versions(connection: &Connection, id: i64) -> Result<Vec<Version>, Refusal> {
    let all = versions_of(connection, Some(id), None)?;
    Ok(all.into_iter().map(|(_, version)| version).collect())
}

/// An image a version is of: its id, its project's and its path.
pub(crate) type Of = (i64, i64, String);

/// The versions of image `image`, else of every image, of `project`, else
/// of every project, each with what it is of, by image, the first first,
/// as [`versions`] reads them.
pub(crate) fn versions_of(
    connection: &Connection,
    image: Option<i64>,
    project: Option<i64>,
) -> Result<Vec<(Of, Version)>, Refusal> {
    let mut statement = connection
        .prepare(
            "SELECT v.seq, v.sha256, v.width, v.height, b.id, b.created_at,
                    (SELECT vd.verdict FROM verdicts vd WHERE vd.version = v.id
                     ORDER BY vd.review DESC LIMIT 1),
                    a.seq, v.image, i.project, i.path, v.scale,
                    coalesce(v.texts, '[]')
             FROM versions v JOIN images i ON i.id = v.image
             JOIN batch_images bi ON bi.version = v.id
             JOIN batches b ON b.id = bi.batch
             LEFT JOIN versions a ON a.id = bi.against
             WHERE (?1 IS NULL OR v.image = ?1) AND (?2 IS NULL OR i.project = ?2)
             AND bi.outcome != 'unchanged' ORDER BY v.image, v.seq",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map(params![image, project], |row| {
            let of = (row.get(8)?, row.get(9)?, row.get(10)?);
            Ok((of, version(row)?))
        })
        .map_err(failed)?;
    rows.collect::<Result<_, _>>().map_err(failed)
}

/// A row of `versions`, read.
fn version(row: &Row<'_>) -> rusqlite::Result<Version> {
    let verdict: Option<String> = row.get(6)?;
    let texts: String = row.get(12)?;
    let texts = serde_json::from_str(&texts).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(12, rusqlite::types::Type::Text, error.into())
    })?;
    Ok(Version {
        texts,
        verdict: verdict.as_deref().and_then(Verdict::parse),
        seq: row.get(0)?,
        sha256: row.get(1)?,
        width: row.get(2)?,
        height: row.get(3)?,
        scale: row.get(11)?,
        batch: row.get(4)?,
        created_at: row.get(5)?,
        previous: row.get(7)?,
    })
}

#[cfg(test)]
mod tests {
    use rusqlite::{Connection, Row};

    #[test]
    fn malformed_flows_name_the_batch_and_parse_error() {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE batches (id INTEGER, flows TEXT);
                 INSERT INTO batches VALUES (42, '[');",
            )
            .unwrap();
        let refusal = super::declared(&connection, 42).unwrap_err();
        let agent_cli_runtime::Refusal::Store { message } = refusal else {
            panic!("{refusal:?}");
        };
        assert!(
            message.contains("batch 42 recorded flows that do not parse: EOF"),
            "{message}"
        );
    }

    #[test]
    fn a_version_whose_texts_do_not_parse_is_an_error_naming_their_column() {
        let connection = Connection::open_in_memory().unwrap();
        let version = |texts: &str| {
            connection.query_row(
                "SELECT 1, 'abc', 2, 3, 4, 5, NULL, NULL, 0, 0, '', 1, ?1",
                [texts],
                super::version,
            )
        };
        let said = r#"[{"commit":"c1","text":"wider"}]"#;
        assert_eq!(version(said).unwrap().texts.len(), 1);
        match version("[") {
            Err(rusqlite::Error::FromSqlConversionFailure(12, rusqlite::types::Type::Text, _)) => {}
            other => panic!("not refused as column 12's text: {other:?}"),
        }
    }

    #[test]
    fn title_uses_the_flow_of_the_last_batch_that_named_the_image() {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                r#"CREATE TABLE batches (id INTEGER, flows TEXT);
                   CREATE TABLE batch_images (batch INTEGER, image INTEGER, screen TEXT, state TEXT);
                   INSERT INTO batch_images VALUES
                     (1, 7, 'cart', 'empty'), (2, 7, 'cart', 'full'), (3, 7, NULL, NULL);
                   INSERT INTO batches VALUES (2, '[{"name":"Checkout","description":"Buy items",
                     "steps":[{"screen":"cart","state":"full","name":"Review order",
                               "description":"Confirm items"}]}]');"#,
            )
            .unwrap();
        assert_eq!(
            super::titled(&connection, 7, "cart.png").unwrap(),
            "Checkout, Review order"
        );
    }

    /// What `at` reads of column 0 of a row holding `text`.
    fn read<T>(text: &str, at: fn(&Row<'_>, usize) -> rusqlite::Result<T>) -> rusqlite::Result<T> {
        let connection = Connection::open_in_memory().unwrap();
        connection.query_row("SELECT ?1", [text], |row| at(row, 0))
    }

    /// The message of the error naming a column of text no parse reads.
    fn refused<T: std::fmt::Debug>(read: rusqlite::Result<T>) -> String {
        match read {
            Err(rusqlite::Error::InvalidColumnType(0, message, rusqlite::types::Type::Text)) => {
                message
            }
            other => panic!("not refused as column 0's text: {other:?}"),
        }
    }

    #[test]
    fn an_outcome_the_store_never_writes_is_an_error_naming_it() {
        assert_eq!(
            read("changed", super::outcome_at).unwrap(),
            lightbox_core::Change::Changed
        );
        let message = refused(read("moved", super::outcome_at));
        assert_eq!(message, "an image's outcome, `moved`");
    }

    #[test]
    fn a_state_the_store_never_writes_is_an_error_naming_it() {
        assert_eq!(
            read("done", super::state_at).unwrap(),
            lightbox_core::State::Done
        );
        let message = refused(read("lost", super::state_at));
        assert_eq!(message, "a state, `lost`");
    }

    #[test]
    fn a_review_s_delivery_the_store_never_writes_is_an_error_naming_it() {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE reviews (id INTEGER, summary TEXT, submitted_at INTEGER,
                     delivery TEXT, issue TEXT, reason TEXT, asked INTEGER);
                 INSERT INTO reviews VALUES (2, 'lost', 6, 'mislaid', NULL, NULL, NULL);",
            )
            .unwrap();
        let kept = "INSERT INTO reviews VALUES (1, 'kept', 5, 'delivered', ?1, NULL, NULL)";
        connection.execute(kept, ["app#7"]).unwrap();
        let read = super::reviews(&connection, "r.id = ?1", [1]).unwrap();
        let delivered = lightbox_core::Delivery::Delivered {
            issue: Some("app#7".into()),
            joined: false,
        };
        assert_eq!(read[0].delivery, delivered);
        let refusal = super::reviews(&connection, "r.id = ?1", [2]).unwrap_err();
        let agent_cli_runtime::Refusal::Store { message } = refusal else {
            panic!("not refused as the store's: {refusal:?}");
        };
        assert!(
            message.contains("a review's delivery, `mislaid`"),
            "{message}"
        );
    }

    #[test]
    fn a_text_verdict_the_store_never_writes_is_an_error_naming_it() {
        assert_eq!(
            read("ignore", crate::review::text_verdict_at).unwrap(),
            lightbox_core::TextVerdict::Ignore
        );
        let message = refused(read("shrug", crate::review::text_verdict_at));
        assert_eq!(message, "a text item's verdict, `shrug`");
    }

    #[test]
    fn a_comment_s_geometry_off_the_picture_s_grid_is_an_error() {
        let geometry = |x: i64, width: Option<i64>| {
            let connection = Connection::open_in_memory().unwrap();
            connection.query_row("SELECT ?1, 2, ?2, ?2", (x, width), |row| {
                crate::review::geometry_at(row, 0)
            })
        };
        let region = lightbox_core::Geometry::Region {
            x: 1,
            y: 2,
            width: 3,
            height: 3,
        };
        assert_eq!(geometry(1, Some(3)).unwrap(), region);
        let point = lightbox_core::Geometry::Point { x: 1, y: 2 };
        assert_eq!(geometry(1, None).unwrap(), point);
        match geometry(-1, None) {
            Err(rusqlite::Error::InvalidColumnType(0, message, rusqlite::types::Type::Integer)) => {
                assert_eq!(message, "a comment's geometry");
            }
            other => panic!("not refused as column 0's geometry: {other:?}"),
        }
    }
}
