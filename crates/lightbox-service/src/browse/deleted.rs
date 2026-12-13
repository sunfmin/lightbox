//! What a project's tests no longer draw (ADR 0016), read from the batches
//! the inbox counts: `lightbox_core::deleted` decides it.

use std::collections::{BTreeMap, BTreeSet};

use agent_cli_runtime::Refusal;
use lightbox_core::Flow;
use lightbox_core::deleted::{
    Count, Deleted, DeletedDirectory, DeletedFlow, DeletedPicture, DeletedScreen, DeletedState,
    Gone, GoneFlow, Moment, Run, flows, kept, picture,
};
use lightbox_core::language::folds;
use lightbox_core::view::{Project, directory};
use rusqlite::{Connection, params};
use serde::de::DeserializeOwned;

use super::{latest, open, project, project_id, shown_flows, used, versions_of};
use crate::inbox::named;
use crate::landed::settle;
use crate::language::chosen;
use crate::{Process, failed};

/// One reading of a project's batch history. The desk uses [`Found::count`]
/// and the flows kept from the latest declaration. The inbox, gap checks
/// and doctor ask [`Found::contains_image`] which pictures to leave out.
/// Only the Deleted list needs the versions and batches that dropped them.
pub(crate) struct Found {
    images: BTreeMap<i64, (i64, Gone)>,
    flows: Vec<GoneFlow>,
    pub kept: Vec<Flow>,
}

impl Found {
    /// Whether a later run dropped this image.
    pub fn contains_image(&self, image: i64) -> bool {
        self.images.contains_key(&image)
    }

    /// How much it is, as the desk says it.
    pub fn count(&self) -> Count {
        Count {
            flows: self.flows.len(),
            pictures: self.images.len(),
        }
    }
}

#[cfg(test)]
thread_local! {
    static GONE_CALLS: std::cell::RefCell<Vec<i64>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Resets and returns the project ids passed to [`gone`] on this thread.
#[cfg(test)]
pub(crate) fn take_gone_calls() -> Vec<i64> {
    GONE_CALLS.with(|calls| std::mem::take(&mut *calls.borrow_mut()))
}

/// What of project `id` is deleted: every batch counts unless the project
/// is in `landing`, then only those landed (ADR 0015).
pub(crate) fn gone(
    connection: &Connection,
    id: i64,
    landing: &BTreeSet<i64>,
) -> Result<Found, Refusal> {
    #[cfg(test)]
    GONE_CALLS.with(|calls| calls.borrow_mut().push(id));
    let runs = runs(connection, id, landing.contains(&id))?;
    let batches = serde_json::Value::from_iter(runs.iter().map(|run| run.moment.batch));
    // SQLite answers `v.seq` from the row that holds the `max`.
    let mut statement = connection
        .prepare(
            "SELECT i.id, i.path, max(bi.batch), v.seq FROM images i
             JOIN batch_images bi ON bi.image = i.id JOIN versions v ON v.id = bi.version
             WHERE i.project = ?1 AND bi.batch IN (SELECT value FROM json_each(?2))
             GROUP BY i.id",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map(params![id, batches.to_string()], |row| {
            let path: String = row.get(1)?;
            Ok((row.get(0)?, path, row.get(2)?, row.get(3)?))
        })
        .map_err(failed)?;
    let mut images = BTreeMap::new();
    for row in rows {
        let (image, path, last, seq) = row.map_err(failed)?;
        if let Some(gone) = picture(&path, last, &runs) {
            images.insert(image, (seq, gone));
        }
    }
    let flows = flows(&runs);
    // A missing flow file declares nothing. An empty one replaces the last.
    let declared = runs
        .into_iter()
        .rev()
        .find_map(|run| run.flows)
        .unwrap_or_default();
    Ok(Found {
        images,
        kept: kept(declared, &flows),
        flows,
    })
}

/// Project `id`'s batches that count, the first first: with `landed`, only
/// those landed.
fn runs(connection: &Connection, id: i64, landed: bool) -> Result<Vec<Run>, Refusal> {
    let mut statement = connection
        .prepare(
            "SELECT b.id, b.commit_sha, b.created_at, b.directories, b.descends, b.flows
             FROM batches b WHERE (b.landed = 1 OR NOT ?2) AND b.project = ?1
             ORDER BY b.id",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map(params![id, landed], |row| {
            let moment = Moment {
                batch: row.get(0)?,
                commit: row.get(1)?,
                at: row.get(2)?,
            };
            let recorded: (String, String) = (row.get(3)?, row.get(4)?);
            Ok((moment, recorded, row.get::<_, Option<String>>(5)?))
        })
        .map_err(failed)?;
    let mut runs = Vec::new();
    for row in rows {
        let (moment, (directories, descends), flows) = row.map_err(failed)?;
        let batch = moment.batch;
        runs.push(Run {
            moment,
            directories: parsed(batch, &directories)?,
            descends: parsed(batch, &descends)?,
            flows: flows.map(|flows| parsed(batch, &flows)).transpose()?,
        });
    }
    Ok(runs)
}

/// What batch `batch` recorded as `json`, read.
pub(crate) fn parsed<T: DeserializeOwned>(batch: i64, json: &str) -> Result<T, Refusal> {
    serde_json::from_str(json).map_err(|error| Refusal::Store {
        message: format!("batch {batch} recorded `{json}`, which does not parse: {error}"),
    })
}

/// `deleted`: what is deleted of the project named `name`, as `add`
/// answered it; none when the store holds no such project.
pub fn of(process: &Process, name: &str) -> Result<Option<Deleted>, Refusal> {
    match project_id(open(process)?.connection(), name)? {
        Some(id) => page(process, id),
        None => Ok(None),
    }
}

/// What is deleted of project `id`.
pub fn page(process: &Process, id: i64) -> Result<Option<Deleted>, Refusal> {
    let mut store = open(process)?;
    let landing = settle(process, store.connection(), Some(id))?;
    let connection = store.connection();
    let Some(project) = project(connection, id)? else {
        return Ok(None);
    };
    let found = gone(connection, id, &landing)?;
    let chosen = chosen(connection)?;
    let flows = deleted_flows(connection, id, found.flows, &chosen)?;
    listed(connection, project, flows, &found.images, &chosen, &landing).map(Some)
}

/// The flows and steps `gone` of project `id`, each step with its latest
/// picture up to the batch that dropped it.
fn deleted_flows(
    connection: &Connection,
    id: i64,
    gone: Vec<GoneFlow>,
    chosen: &[String],
) -> Result<Vec<DeletedFlow>, Refusal> {
    let used = used(connection, id)?;
    let mut flows = Vec::new();
    for GoneFlow { flow, whole, gone } in gone {
        let upto = gone.dropped.batch;
        let shown = shown_flows(vec![flow], &used, chosen, |step| {
            latest(connection, id, step, upto)
        })?;
        flows.extend(shown.into_iter().map(|flow| DeletedFlow {
            whole,
            flow,
            gone: gone.clone(),
        }));
    }
    Ok(flows)
}

/// What is deleted of `project`: `flows` and the pictures `images`, those a
/// manifest named by screen and state, the others by directory; of those
/// dropped together, the ones in the languages `chosen` first.
fn listed(
    connection: &Connection,
    project: Project,
    flows: Vec<DeletedFlow>,
    images: &BTreeMap<i64, (i64, Gone)>,
    chosen: &[String],
    landing: &BTreeSet<i64>,
) -> Result<Deleted, Refusal> {
    let mut shows = named(connection, landing, Some(project.id))?;
    let mut pictures = Vec::new();
    for ((image, _, path), version) in versions_of(connection, None, Some(project.id))? {
        let Some((_, gone)) = images.get(&image).filter(|(seq, _)| *seq == version.seq) else {
            continue;
        };
        let (state, variant) = shows.remove(&image).unwrap_or_default();
        let picture = DeletedPicture {
            image,
            path,
            variant,
            version,
            gone: gone.clone(),
        };
        pictures.push((state, picture));
    }
    // Each group stands where its latest dropped picture does.
    pictures.sort_by(|(_, a), (_, b)| {
        let dropped = b.gone.dropped.batch.cmp(&a.gone.dropped.batch);
        let folded = folds(&a.variant, chosen).cmp(&folds(&b.variant, chosen));
        dropped.then(folded).then_with(|| a.path.cmp(&b.path))
    });
    let mut screens: Vec<DeletedScreen> = Vec::new();
    let mut directories: Vec<DeletedDirectory> = Vec::new();
    for (state, picture) in pictures {
        let Some((screen, state)) = state else {
            let directory = directory(&picture.path).to_owned();
            let new = |directory| DeletedDirectory {
                directory,
                pictures: Vec::new(),
            };
            group(&mut directories, directory, |group| &group.directory, new)
                .pictures
                .push(picture);
            continue;
        };
        let screen = group(
            &mut screens,
            screen,
            |group| &group.screen,
            |screen| DeletedScreen {
                screen,
                states: Vec::new(),
            },
        );
        group(
            &mut screen.states,
            state,
            |group| &group.state,
            |state| DeletedState {
                state,
                pictures: Vec::new(),
            },
        )
        .pictures
        .push(picture);
    }
    Ok(Deleted {
        project,
        flows,
        screens,
        directories,
    })
}

/// The one of `groups` named `name`, made by `new` at their end when there
/// is none.
fn group<T>(
    groups: &mut Vec<T>,
    name: String,
    named: impl Fn(&T) -> &String,
    new: impl FnOnce(String) -> T,
) -> &mut T {
    let at = match groups.iter().position(|group| *named(group) == name) {
        Some(at) => at,
        None => {
            groups.push(new(name));
            groups.len() - 1
        }
    };
    &mut groups[at]
}

#[cfg(test)]
mod tests {
    use agent_cli_runtime::Refusal;

    #[test]
    fn what_a_batch_recorded_that_does_not_parse_names_the_batch_and_the_text() {
        let read: Vec<String> = super::parsed(7, r#"["shots"]"#).unwrap();
        assert_eq!(read, ["shots"]);
        let refusal = super::parsed::<Vec<String>>(7, "[").unwrap_err();
        let Refusal::Store { message } = refusal else {
            panic!("not refused as the store's: {refusal:?}");
        };
        assert!(
            message.starts_with("batch 7 recorded `[`, which does not parse: EOF"),
            "{message}"
        );
    }
}
