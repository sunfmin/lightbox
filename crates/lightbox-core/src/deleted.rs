//! What the tests no longer draw (ADR 0016): a picture a later run of its
//! directory lacks, and a flow or a step a later flow file lacks. Read from
//! the batches each time, never kept: one that draws it again brings it
//! back.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::view::{FlowShown, Project, Version};
use crate::{Flow, Step};

/// A batch the inbox counts (ADR 0015), as far as it says what is gone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub moment: Moment,
    /// The directories it speaks for, from the repo's root, empty for the
    /// root: those `add` was given, whole; none for a partial run.
    pub directories: Vec<String>,
    /// The batches before it its code comes after: only what one of them
    /// drew or declared last can it have dropped.
    pub descends: Vec<i64>,
    /// The flows its repo declared; none without a flow file.
    pub flows: Option<Vec<Flow>>,
}

/// A batch, its commit, and when it was added, in seconds since the epoch.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Moment {
    pub batch: i64,
    pub commit: Option<String>,
    pub at: i64,
}

/// When a thing was last drawn, a flow declared, and what dropped it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Gone {
    pub last: Moment,
    pub dropped: Moment,
}

/// Whether `path`, from a worktree's root, is `given` or under it; every
/// path is under the root, the empty one.
pub fn under(path: &str, given: &str) -> bool {
    given.is_empty()
        || path
            .strip_prefix(given)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// What became of a thing batch `last` was the last of `runs`, the first
/// first, to hold: dropped by the first after it whose code comes after it
/// and that `speaks` for it; none while none did.
fn gone(last: i64, runs: &[Run], speaks: impl Fn(&Run) -> bool) -> Option<Gone> {
    let held = runs.iter().find(|run| run.moment.batch == last)?;
    let dropped = runs
        .iter()
        .find(|run| run.moment.batch > last && run.descends.contains(&last) && speaks(run))?;
    Some(Gone {
        last: held.moment.clone(),
        dropped: dropped.moment.clone(),
    })
}

/// What became of the picture at `path`, which batch `last` was the last of
/// `runs` to draw: dropped by a run of a directory it is under.
pub fn picture(path: &str, last: i64, runs: &[Run]) -> Option<Gone> {
    gone(last, runs, |run| {
        run.directories.iter().any(|given| under(path, given))
    })
}

/// A flow deleted, or some steps of one that stays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoneFlow {
    /// As last declared: every step it had then; only those deleted when
    /// the flow is not `whole`.
    pub flow: Flow,
    pub whole: bool,
    pub gone: Gone,
}

/// The flows and steps the flow files of `runs`, the first first, no longer
/// declare, the latest dropped first. A flow is known by its name, a step
/// by its flow and its screen state: one reworded is the same.
pub fn flows(runs: &[Run]) -> Vec<GoneFlow> {
    let mut flows: BTreeMap<&str, (i64, &Flow)> = BTreeMap::new();
    let mut steps: BTreeMap<(&str, &str, &str), (i64, &Step)> = BTreeMap::new();
    for run in runs {
        for flow in run.flows.iter().flatten() {
            flows.insert(&flow.name, (run.moment.batch, flow));
            for step in &flow.steps {
                let key = (
                    flow.name.as_str(),
                    step.screen.as_str(),
                    step.state.as_str(),
                );
                steps.insert(key, (run.moment.batch, step));
            }
        }
    }
    let declares = |run: &Run| run.flows.is_some();
    let mut deleted: Vec<GoneFlow> = Vec::new();
    for (last, flow) in flows.values() {
        if let Some(gone) = gone(*last, runs, declares) {
            deleted.push(GoneFlow {
                flow: (*flow).clone(),
                whole: true,
                gone,
            });
        }
    }
    for ((name, _, _), (last, step)) in &steps {
        // One its flow last declared went with it, if it went.
        let Some((declared, flow)) = flows.get(name).filter(|(declared, _)| declared > last) else {
            continue;
        };
        let Some(gone) = gone(*last, runs, declares).filter(|gone| gone.dropped.batch <= *declared)
        else {
            continue;
        };
        let beside = deleted
            .iter_mut()
            .find(|entry| !entry.whole && entry.flow.name == *name && entry.gone == gone);
        match beside {
            Some(entry) => entry.flow.steps.push((*step).clone()),
            None => deleted.push(GoneFlow {
                flow: Flow {
                    name: flow.name.clone(),
                    description: flow.description.clone(),
                    steps: vec![(*step).clone()],
                },
                whole: false,
                gone,
            }),
        }
    }
    deleted.sort_by_key(|entry| std::cmp::Reverse(entry.gone.dropped.batch));
    deleted
}

/// `declared` without the flows and steps `deleted`.
pub fn kept(mut declared: Vec<Flow>, deleted: &[GoneFlow]) -> Vec<Flow> {
    for entry in deleted {
        let name = &entry.flow.name;
        if entry.whole {
            declared.retain(|flow| flow.name != *name);
        }
        for flow in declared.iter_mut().filter(|flow| flow.name == *name) {
            let gone = |step: &Step| {
                (entry.flow.steps.iter())
                    .any(|gone| gone.screen == step.screen && gone.state == step.state)
            };
            flow.steps.retain(|step| !gone(step));
        }
    }
    declared.retain(|flow| !flow.steps.is_empty());
    declared
}

/// How much of a project is deleted: the entries of its Deleted page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Count {
    /// Flows, and flows that lost a step.
    pub flows: usize,
    pub pictures: usize,
}

/// `deleted`'s answer and a project's Deleted page: the flows first, then
/// the screens with their states, then the pictures no manifest named by
/// directory, in each the latest dropped first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Deleted {
    #[serde(flatten)]
    pub project: Project,
    pub flows: Vec<DeletedFlow>,
    pub screens: Vec<DeletedScreen>,
    pub directories: Vec<DeletedDirectory>,
}

/// A flow deleted, or the steps deleted of one that stays, each step with
/// its latest picture up to the batch that dropped it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct DeletedFlow {
    /// Whether the flow itself is deleted, not only these steps of it.
    pub whole: bool,
    #[serde(flatten)]
    pub flow: FlowShown,
    #[serde(flatten)]
    pub gone: Gone,
}

/// A screen with pictures deleted, by state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct DeletedScreen {
    pub screen: String,
    pub states: Vec<DeletedState>,
}

/// A screen's state, and each of its pictures deleted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct DeletedState {
    pub state: String,
    pub pictures: Vec<DeletedPicture>,
}

/// A directory, from the repo's root, with pictures deleted that no
/// manifest named.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct DeletedDirectory {
    pub directory: String,
    pub pictures: Vec<DeletedPicture>,
}

/// A picture deleted: its image, its variant, and the version last drawn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct DeletedPicture {
    pub image: i64,
    pub path: String,
    /// Empty when no manifest named it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variant: BTreeMap<String, String>,
    pub version: Version,
    #[serde(flatten)]
    pub gone: Gone,
}
