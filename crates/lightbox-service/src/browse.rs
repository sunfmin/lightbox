//! What the browse pages read of the store: projects, their batches, a
//! batch's images, an image's history, a version beside its baseline, and
//! a blob. Each answers none when what it was asked for is not there.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub mod deleted;

use agent_cli_runtime::Refusal;
use agent_cli_runtime::db::Store;
use lightbox_core::alignment::since;
use lightbox_core::card::title;
use lightbox_core::changed::Look;
use lightbox_core::desk::short;
use lightbox_core::language::folds;
use lightbox_core::view::{
    self, BatchPage, BatchRow, Batches, Clashed, Comment, Compared, Comparison, Directory,
    FlowShown, History, Latest, Past, Picture, Project, ProjectFlows, ProjectRow, Projects,
    Remarked, ReviewRow, Screen, ScreenState, Shown, StepShown, Tally, Variant, Version, commons,
    directory, in_flows,
};
use lightbox_core::{
    BINARY, Change, Delivery, Flow, STEPS, State, Step, Verdict, baseline, together,
};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::inbox::awaited;
use crate::landed::settle;
use crate::language::offered;
use crate::review::geometry_at;
use crate::{
    Process, blobs, changed, delivery, difference, failed, io, rendered_in, text, variant_set,
};

/// The store, opened and migrated.
pub(crate) fn open(process: &Process) -> Result<Store, Refusal> {
    Store::open(BINARY, process.db.as_deref(), STEPS)
}

/// Every project, the one with the latest batch first.
pub fn projects(process: &Process) -> Result<Projects, Refusal> {
    let mut store = open(process)?;
    let connection = store.connection();
    let mut statement = connection
        .prepare(
            "SELECT p.id, p.origin, count(DISTINCT i.id), count(DISTINCT bi.batch),
                    max(b.created_at)
             FROM projects p
             LEFT JOIN images i ON i.project = p.id
             LEFT JOIN batch_images bi ON bi.image = i.id
             LEFT JOIN batches b ON b.id = bi.batch
             GROUP BY p.id ORDER BY max(b.created_at) DESC, p.id DESC",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map([], |row| {
            Ok(ProjectRow {
                project: project_at(row)?,
                images: row.get(2)?,
                batches: row.get(3)?,
                latest: row.get(4)?,
            })
        })
        .map_err(failed)?;
    let projects = rows.collect::<Result<_, _>>().map_err(failed)?;
    Ok(Projects { projects })
}

/// Project `id`'s batches, the latest first.
pub fn batches(process: &Process, id: i64) -> Result<Option<Batches>, Refusal> {
    let mut store = open(process)?;
    let connection = store.connection();
    let Some(project) = project(connection, id)? else {
        return Ok(None);
    };
    let landing = settle(connection, Some(id))?;
    let deleted = deleted::gone(connection, id, &landing)?.count();
    let batches = batch_rows(connection, "i.project = ?1", id)?;
    let mut texts = text::shown(connection, id, false)?;
    texts.reverse();
    Ok(Some(Batches {
        project,
        batches,
        deleted,
        texts,
    }))
}

/// One image of a batch, as its row says: the image, its path, what the
/// batch did to it, the version it saw, its project, and what it shows.
struct Pictured {
    image: i64,
    path: String,
    outcome: Change,
    seq: i64,
    project: i64,
    shot: Option<(String, String, String)>,
    /// The variant set the version it was measured against was rendered
    /// in, as `rendered_in` reads it.
    rendered: Option<String>,
}

/// Batch `id`'s page: the images a manifest named by screen and state,
/// the others by directory, those unchanged in it only with `all`.
pub fn batch(process: &Process, id: i64, all: bool) -> Result<Option<BatchPage>, Refusal> {
    let mut store = open(process)?;
    let connection = store.connection();
    let Some(batch) = batch_rows(connection, "b.id = ?1", id)?.pop() else {
        return Ok(None);
    };
    let mut directories: BTreeMap<String, Vec<Shown>> = BTreeMap::new();
    let (clashed, rows) = clashed(batch_images(connection, id)?);
    let (states, others) = grouped(rows);
    let first = states.values().flatten().map(|(_, row)| row);
    let project_id = first
        .chain(&others)
        .chain(&clashed)
        .map(|row| row.project)
        .next();
    let mut clashes = Vec::new();
    for row in clashed {
        if let Some(clashed) = clash(connection, id, row)? {
            clashes.push(clashed);
        }
    }
    let mut folded = 0;
    for row in others {
        if row.outcome == Change::Unchanged && !all {
            folded += 1;
            continue;
        }
        if let Some(shown) = shown(connection, row)? {
            let directory = directory(&shown.path).to_owned();
            directories.entry(directory).or_default().push(shown);
        }
    }
    let Some(project_id) = project_id else {
        return Ok(None);
    };
    let Some(project) = project(connection, project_id)? else {
        return Ok(None);
    };
    let used = used(connection, project_id)?;
    let languages = offered(connection, Some(project_id))?;
    let chosen = &languages.chosen;
    let declared = declared(connection, id)?;
    let mut screens: Vec<Screen> = Vec::new();
    let mut rendered: BTreeMap<(String, String), ScreenState> = BTreeMap::new();
    for ((screen, state), rows) in states {
        let Some(outcome) = together(rows.iter().map(|(_, row)| row.outcome)) else {
            continue;
        };
        let stepped = in_flows(&declared, &screen, &state);
        if outcome == Change::Unchanged && !all && !stepped {
            folded += u32::try_from(rows.len()).unwrap_or(u32::MAX);
            continue;
        }
        let state = screen_state(connection, id, state, outcome, rows, &used, chosen)?;
        if stepped {
            rendered.insert((screen, state.state.clone()), state);
            continue;
        }
        match screens.last_mut() {
            Some(last) if last.screen == screen => last.states.push(state),
            _ => screens.push(Screen {
                screen,
                states: vec![state],
            }),
        }
    }
    let directories = directories
        .into_iter()
        .map(|(directory, images)| Directory { directory, images })
        .collect();
    let flows = shown_flows(declared, &used, chosen, |step| {
        let key = (step.screen.clone(), step.state.clone());
        if let Some(state) = rendered.get(&key) {
            return Ok(Found::Rendered(state.clone()));
        }
        latest(connection, project_id, step, None, id, "[]")
    })?;
    let reviews = reviews(connection, "r.batch = ?1", [id])?;
    let mut page = BatchPage {
        awaited: awaited_batches(connection, &project)?,
        project,
        batch,
        all,
        languages,
        flows,
        screens,
        clashes,
        directories,
        folded,
        reviews,
    };
    difference::fill(process, |each| difference::batch(&mut page, each))?;
    Ok(Some(page))
}

/// The batches of `project` whose review an agent waits on.
fn awaited_batches(connection: &Connection, project: &Project) -> Result<Vec<i64>, Refusal> {
    let all = awaited(connection)?.into_iter();
    let here = all.filter(|(of, _)| *of == project.id);
    Ok(here.map(|(_, awaited)| awaited.batch).collect())
}

/// The screen state `state` of batch `id`, `outcome` what the batch did
/// to it: each of its `rows`' pictures in its variant, those shown for it,
/// by `used`, and those folded, in none of the languages `chosen`.
fn screen_state(
    connection: &Connection,
    id: i64,
    state: String,
    outcome: Change,
    rows: Vec<(String, Pictured)>,
    used: &BTreeMap<String, u32>,
    chosen: &[String],
) -> Result<ScreenState, Refusal> {
    let variants = variants(connection, id, rows)?;
    let folded = (variants.iter().enumerate())
        .filter(|(_, variant)| folds(&variant.variant, chosen))
        .map(|(at, _)| at)
        .collect();
    let mut state = ScreenState {
        state,
        outcome,
        representative: 0,
        beside: Vec::new(),
        folded,
        variants,
    };
    show(&mut state, &[], used, chosen);
    Ok(state)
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
        let variant = serde_json::from_str(&variant).map_err(|error| Refusal::Store {
            message: format!(
                "batch {id} recorded the variant `{variant}` of {}: {error}",
                row.path
            ),
        })?;
        if let Some(shown) = shown(connection, row)? {
            variants.push(Variant { variant, shown });
        }
    }
    variants.sort_by(|a, b| {
        a.variant
            .cmp(&b.variant)
            .then(a.shown.path.cmp(&b.shown.path))
    });
    Ok(variants)
}

/// Project `id`'s flows page: the flows of the latest batch on `branch`
/// that declared any, each step with the latest picture of it a batch on
/// `branch` rendered; what is deleted (ADR 0016) left out.
pub fn flows(process: &Process, id: i64, branch: &str) -> Result<Option<ProjectFlows>, Refusal> {
    let mut store = open(process)?;
    let connection = store.connection();
    let Some(project) = project(connection, id)? else {
        return Ok(None);
    };
    let batch: Option<i64> = connection
        .query_row(
            "SELECT b.id FROM batches b WHERE b.flows IS NOT NULL AND b.branch = ?2
             AND EXISTS (SELECT 1 FROM batch_images bi JOIN images i ON i.id = bi.image
                         WHERE bi.batch = b.id AND i.project = ?1)
             ORDER BY b.id DESC LIMIT 1",
            params![id, branch],
            |row| row.get(0),
        )
        .optional()
        .map_err(failed)?;
    let declared = match batch {
        Some(batch) => declared(connection, batch)?,
        None => Vec::new(),
    };
    let landing = settle(connection, Some(id))?;
    let gone = deleted::gone(connection, id, &landing)?;
    let declared = lightbox_core::deleted::kept(declared, &gone.flows);
    let deleted = serde_json::Value::from_iter(gone.images.keys().copied()).to_string();
    let used = used(connection, id)?;
    let languages = offered(connection, Some(id))?;
    let flows = shown_flows(declared, &used, &languages.chosen, |step| {
        latest(connection, id, step, Some(branch), i64::MAX, &deleted)
    })?;
    let mut page = ProjectFlows {
        project,
        branch: branch.to_owned(),
        batch,
        languages,
        flows,
    };
    difference::fill(process, |each| difference::flows(&mut page.flows, each))?;
    Ok(Some(page))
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
                                latest: Latest {
                                    batch,
                                    variant,
                                    beside: shown.collect(),
                                },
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

/// What of `step`'s screen state in project `project` the latest batch,
/// up to batch `upto` and on `branch` when one is named, rendered: each
/// of its variants; a gap when none did. The images `but`, a JSON array of
/// their ids, do not count.
fn latest(
    connection: &Connection,
    project: i64,
    step: &Step,
    branch: Option<&str>,
    upto: i64,
    but: &str,
) -> Result<Found, Refusal> {
    let batch: Option<i64> = connection
        .query_row(
            "SELECT max(bi.batch) FROM batch_images bi JOIN images i ON i.id = bi.image
             JOIN batches b ON b.id = bi.batch
             WHERE i.project = ?1 AND bi.screen = ?2 AND bi.state = ?3
             AND (?4 IS NULL OR b.branch = ?4) AND bi.batch <= ?5
             AND bi.image NOT IN (SELECT value FROM json_each(?6))",
            params![project, step.screen, step.state, branch, upto, but],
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
fn batch_images(connection: &Connection, id: i64) -> Result<Vec<Pictured>, Refusal> {
    let mut statement = connection
        .prepare(&format!(
            "SELECT bi.image, i.path, bi.outcome, v.seq, i.project, bi.screen, bi.state,
                    bi.variants, {}
             FROM batch_images bi JOIN images i ON i.id = bi.image
             JOIN versions v ON v.id = bi.version
             WHERE bi.batch = ?1 ORDER BY i.path",
            rendered_in("bi.against", "bi.batch")
        ))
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
                rendered: row.get(8)?,
                path,
            })
        })
        .map_err(failed)?;
    rows.collect::<Result<_, _>>().map_err(failed)
}

/// `rows` split: those that were a clash (ADR 0010), shown apart; the others.
fn clashed(rows: Vec<Pictured>) -> (Vec<Pictured>, Vec<Pictured>) {
    rows.into_iter()
        .partition(|row| row.outcome == Change::Clash)
}

/// `row`, a clash of batch `id`, with its variant set and that of the
/// version it was measured against; none when the store holds no such
/// version.
fn clash(connection: &Connection, id: i64, mut row: Pictured) -> Result<Option<Clashed>, Refusal> {
    let set = |key: Option<&str>, path: &str| {
        key.map(|key| variant_set(key, id, path))
            .transpose()
            .map(Option::unwrap_or_default)
    };
    let variants = row.shot.take().map(|(_, _, variants)| variants);
    let clash = lightbox_core::Clash {
        against: set(row.rendered.as_deref(), &row.path)?,
        variants: set(variants.as_deref(), &row.path)?,
    };
    Ok(shown(connection, row)?.map(|shown| Clashed { clash, shown }))
}

/// The outcome in column `column` of `row`.
fn outcome_at(row: &Row<'_>, column: usize) -> rusqlite::Result<Change> {
    let outcome: String = row.get(column)?;
    Change::parse(&outcome).ok_or_else(|| {
        let message = format!("an image's outcome, `{outcome}`");
        rusqlite::Error::InvalidColumnType(column, message, rusqlite::types::Type::Text)
    })
}

/// `row`'s image as the batch saw it; none when the store holds no such
/// version.
fn shown(connection: &Connection, row: Pictured) -> Result<Option<Shown>, Refusal> {
    let compared = compared(connection, row.image, row.seq)?;
    Ok(compared.map(|compared| Shown {
        image: row.image,
        path: row.path,
        outcome: row.outcome,
        compared,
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

/// Image `id`'s history: every version, the latest first.
pub fn history(process: &Process, id: i64) -> Result<Option<History>, Refusal> {
    let mut store = open(process)?;
    let connection = store.connection();
    let Some((project, path)) = image(connection, id)? else {
        return Ok(None);
    };
    let title = titled(connection, id, &path)?;
    let all = versions(connection, id)?;
    let mut versions = Vec::new();
    for version in all.iter().rev() {
        versions.push(beside(&all, version.clone()));
    }
    let mut page = History {
        project,
        image: id,
        path,
        title,
        versions,
    };
    difference::fill(process, |each| page.versions.iter_mut().for_each(each))?;
    Ok(Some(page))
}

/// Version `seq` of image `id` beside its baseline, with every comment
/// on it and on the versions before it.
pub fn comparison(process: &Process, id: i64, seq: i64) -> Result<Option<Comparison>, Refusal> {
    let mut store = open(process)?;
    let connection = store.connection();
    let Some((project, path)) = image(connection, id)? else {
        return Ok(None);
    };
    let Some(compared) = compared(connection, id, seq)? else {
        return Ok(None);
    };
    let outcome = connection
        .query_row(
            "SELECT outcome FROM batch_images WHERE image = ?1 AND batch = ?2",
            [id, compared.version.batch],
            |row| outcome_at(row, 0),
        )
        .map_err(failed)?;
    let mut page = Comparison {
        awaited: awaited_batches(connection, &project)?,
        project,
        image: id,
        title: titled(connection, id, &path)?,
        path,
        outcome,
        compared,
        comments: comments(connection, "v.image = ?1 AND v.seq <= ?2", params![id, seq])?,
        reviews: reviews(connection, ON_IMAGE, params![id, seq])?,
    };
    difference::fill(process, |each| each(&mut page.compared))?;
    Ok(Some(page))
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
    let look = changed::read::<Look>(connection, id)?;
    // A needs change with no comment beside it speaks by its review's summary.
    let mut statement = connection
        .prepare(
            "SELECT r.id, r.submitted_at, v.seq, c.text, c.state, c.note,
                    coalesce(c.done_at, 0), coalesce(c.done_looks, 0),
                    c.x, c.y, c.width, c.height, c.id AS said
             FROM comments c JOIN versions v ON v.id = c.version JOIN reviews r ON r.id = c.review
             WHERE v.image = ?1
             UNION ALL
             SELECT r.id, r.submitted_at, v.seq, r.summary, r.summary_state, r.summary_note,
                    coalesce(vd.done_at, 0), coalesce(vd.done_looks, 0),
                    NULL, NULL, NULL, NULL, 0
             FROM verdicts vd JOIN versions v ON v.id = vd.version JOIN reviews r ON r.id = vd.review
             WHERE v.image = ?1 AND vd.verdict = 'needs_change' AND NOT EXISTS (
                 SELECT 1 FROM comments c WHERE c.review = vd.review AND c.version = vd.version)
             ORDER BY 1 DESC, said DESC",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map([id], |row| {
            let state = state_at(row, 4)?;
            let placed = row.get::<_, Option<i64>>(8)?.is_some();
            Ok(Remarked {
                review: row.get(0)?,
                submitted_at: row.get(1)?,
                version: row.get(2)?,
                geometry: placed.then(|| geometry_at(row, 8)).transpose()?,
                text: row.get(3)?,
                note: row.get(5)?,
                fresh: state == State::Done && since(look.as_ref(), row.get(6)?, row.get(7)?) == 0,
                state,
            })
        })
        .map_err(failed)?;
    Ok(Some(Past {
        image: id,
        versions,
        said: rows.collect::<Result<_, _>>().map_err(failed)?,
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

/// The reviews of image `?1`'s versions up to `?2`: those that judged or
/// commented on one.
const ON_IMAGE: &str =
    "r.id IN (SELECT vd.review FROM verdicts vd JOIN versions v ON v.id = vd.version
                  WHERE v.image = ?1 AND v.seq <= ?2
                  UNION SELECT c.review FROM comments c JOIN versions v ON v.id = c.version
                  WHERE v.image = ?1 AND v.seq <= ?2)";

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
            "SELECT r.id, r.summary, r.submitted_at, r.delivery, r.issue, r.reason
             FROM reviews r WHERE r.submitted_at IS NOT NULL AND ({filter}) ORDER BY r.id"
        ))
        .map_err(failed)?;
    let rows = statement
        .query_map(values, |row| {
            let state: String = row.get(3)?;
            let delivery = Delivery::of(&state, row.get(4)?, row.get(5)?).ok_or_else(|| {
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

/// Every project's short name, by its id: one name wherever it is shown.
pub fn names(process: &Process) -> Result<BTreeMap<i64, String>, Refusal> {
    let projects = listed(open(process)?.connection())?.into_iter();
    Ok(projects.map(|(project, name)| (project.id, name)).collect())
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

/// Image `id`'s project and path, none when there is none.
fn image(connection: &Connection, id: i64) -> Result<Option<(Project, String)>, Refusal> {
    connection
        .query_row(
            "SELECT p.id, p.origin, i.path FROM images i JOIN projects p ON p.id = i.project
             WHERE i.id = ?1",
            [id],
            |row| {
                let project = Project {
                    id: row.get(0)?,
                    project: row.get(1)?,
                };
                Ok((project, row.get(2)?))
            },
        )
        .optional()
        .map_err(failed)
}

/// The batches `filter` (an SQL condition on `b` and `i`, its one
/// parameter `value`) keeps, the latest first, each with what it did.
fn batch_rows(connection: &Connection, filter: &str, value: i64) -> Result<Vec<BatchRow>, Refusal> {
    let mut statement = connection
        .prepare(&format!(
            "SELECT b.id, b.worktree, b.branch, b.commit_sha, b.created_at, b.submitter,
                    sum(bi.outcome = 'new'), sum(bi.outcome = 'changed'),
                    sum(bi.outcome = 'unchanged'), sum(bi.outcome = 'clash')
             FROM batches b JOIN batch_images bi ON bi.batch = b.id
             JOIN images i ON i.id = bi.image
             WHERE {filter} GROUP BY b.id ORDER BY b.id DESC"
        ))
        .map_err(failed)?;
    let rows = statement
        .query_map(params![value], |row| {
            Ok(BatchRow {
                id: row.get(0)?,
                worktree: row.get(1)?,
                branch: row.get(2)?,
                commit: row.get(3)?,
                created_at: row.get(4)?,
                submitter: row.get(5)?,
                new: row.get(6)?,
                changed: row.get(7)?,
                unchanged: row.get(8)?,
                clash: row.get(9)?,
                states: None,
            })
        })
        .map_err(failed)?;
    let mut batches: Vec<BatchRow> = rows.collect::<Result<_, _>>().map_err(failed)?;
    for batch in &mut batches {
        batch.states = tally(connection, batch.id)?;
    }
    Ok(batches)
}

/// What batch `id` did to the screens' states its pictures show; none
/// when no manifest named one of them.
fn tally(connection: &Connection, id: i64) -> Result<Option<Tally>, Refusal> {
    let (_, rows) = clashed(batch_images(connection, id)?);
    let (states, _) = grouped(rows);
    let mut tallied: Option<Tally> = None;
    for rows in states.values() {
        if let Some(outcome) = together(rows.iter().map(|(_, row)| row.outcome)) {
            tallied.get_or_insert_default().add(outcome);
        }
    }
    Ok(tallied)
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
fn versions(connection: &Connection, id: i64) -> Result<Vec<Version>, Refusal> {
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
                    a.seq, v.image, i.project, i.path, v.scale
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
    Ok(Version {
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

/// Version `seq` of image `id` beside its baseline, none when it has no
/// such version.
fn compared(connection: &Connection, id: i64, seq: i64) -> Result<Option<Compared>, Refusal> {
    let all = versions(connection, id)?;
    let version = all.iter().find(|version| version.seq == seq).cloned();
    Ok(version.map(|version| beside(&all, version)))
}

/// `version` beside its baseline among `all`: the latest of them marked
/// pass before it, else the one its batch measured it against.
pub(crate) fn beside(all: &[Version], version: Version) -> Compared {
    let passed: Vec<i64> = all
        .iter()
        .filter(|other| other.verdict == Some(Verdict::Pass))
        .map(|other| other.seq)
        .collect();
    let seq = baseline(version.seq, version.previous, &passed);
    let baseline = all.iter().find(|other| Some(other.seq) == seq).cloned();
    Compared {
        version,
        baseline,
        difference: None,
    }
}
