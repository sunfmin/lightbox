//! What is missing for the person to follow a project on the desk (ADR
//! 0032), worked out from its pictures and what its repo declares, never
//! guessed: each kind of gap once, with all it is of and its fix. `add`
//! answers the gaps, `next` the same ones as tasks.

use std::collections::{BTreeMap, BTreeSet};

use agent_help::Topic;
use serde::{Deserialize, Serialize};

use crate::deleted::under;
use crate::excuse::excused;
use crate::flow::Method;
use crate::language::{wanted, within};
use crate::lookalike::lookalikes;
use crate::view::directory;
use crate::{BINARY, Batch, Declared, EXCUSES, Excuse, FLOWS, MANIFEST, Shot, VERSION};

/// A picture the project's tests draw now: its path from the repo's root,
/// the screen and state a manifest says it shows, none when none names it,
/// and its variant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    pub path: String,
    pub shows: Option<(String, String)>,
    pub variant: BTreeMap<String, String>,
}

impl Drawn {
    /// The picture at `path`, which shows `shot`.
    pub fn new(path: &str, shot: Option<&Shot>) -> Drawn {
        Drawn {
            path: path.to_owned(),
            shows: shot.map(|shot| (shot.screen.clone(), shot.state.clone())),
            variant: shot.map(|shot| shot.variants.clone()).unwrap_or_default(),
        }
    }
}

/// The project's pictures once `batch` lands, `landed` those before it: its
/// own, and the others but under a directory it speaks for (ADR 0016).
pub fn once_landed(mut landed: Vec<Drawn>, batch: &Batch) -> Vec<Drawn> {
    let drawn: BTreeSet<&str> = batch.images.iter().map(|one| one.path.as_str()).collect();
    landed.retain(|one| {
        let spoken = batch
            .directories
            .iter()
            .any(|given| under(&one.path, given));
        !spoken && !drawn.contains(one.path.as_str())
    });
    let images = batch.images.iter();
    landed.extend(images.map(|one| Drawn::new(&one.path, one.shot.as_ref())));
    landed
}

/// What is missing, in the order it is best put right: a picture's name
/// before the flows that use it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// Pictures no manifest names.
    UnnamedPictures,
    /// Screens and states whose names look like a variant's.
    VariantInName,
    /// Pictures, and no flow file.
    NoFlowFile,
    /// Screens no flow has a step on.
    ScreenInNoFlow,
    /// Steps whose screen state no picture shows.
    StepWithoutPicture,
    /// Labels in no language named, or not in the one wanted.
    LabelLanguage,
    /// Excuses with no reason, or of what is gone.
    BadExcuse,
}

/// What a gap is of: by screen its states, or by directory its files.
pub type Of = BTreeMap<String, Vec<String>>;

/// One kind of gap, all of it, and what puts it right.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Gap {
    pub kind: Kind,
    pub summary: String,
    /// Each screen, with the states concerned, none when it is the screen
    /// itself; of unnamed pictures, each directory with its files. Left out
    /// where the gap is the whole flow file's.
    #[serde(default, skip_serializing_if = "Of::is_empty")]
    pub of: Of,
    pub fix: String,
}

impl Gap {
    /// The gap of `kind`, in `of`, which its `summary` then names.
    fn new(kind: Kind, summary: &str, of: Of, fix: String) -> Gap {
        let names: Vec<&str> = of.keys().map(String::as_str).collect();
        let summary = match names.is_empty() {
            true => summary.to_owned(),
            false => format!("{summary}: {}", names.join(", ")),
        };
        Gap {
            kind,
            summary,
            of,
            fix: format!("{fix} (`{}`)", Method::REFERENCE),
        }
    }

    /// How many things it is of, 1 for the whole flow file.
    fn count(&self) -> usize {
        let each = self.of.values().map(|all| all.len().max(1));
        each.fold(0usize, usize::saturating_add).max(1)
    }
}

/// The gaps of a project that draws `pictures` and whose repo declares
/// `declared`, for a person who chose to read the languages `chosen`.
pub fn gaps(pictures: &[Drawn], declared: &Declared, chosen: &[String]) -> Vec<Gap> {
    let mut states: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut unnamed = Of::new();
    for picture in pictures {
        match &picture.shows {
            Some((screen, state)) => {
                states.entry(screen).or_default().insert(state);
            }
            None => {
                let directory = directory(&picture.path);
                let name = picture
                    .path
                    .strip_prefix(directory)
                    .unwrap_or(&picture.path);
                let files = unnamed.entry(directory.to_owned()).or_default();
                files.push(name.trim_start_matches('/').to_owned());
            }
        }
    }
    let excuses = &declared.excuses;
    let mut looks = lookalikes(pictures);
    looks.retain(|(screen, state)| !excused(&excuses.no_variant, screen, state.as_deref()));
    let mut gaps = Vec::new();
    if !unnamed.is_empty() {
        let fix = format!(
            "have the test that draws them write a {MANIFEST} naming each one's screen, state and variants"
        );
        let summary = "pictures no manifest names, in";
        gaps.push(Gap::new(Kind::UnnamedPictures, summary, unnamed, fix));
    }
    if !looks.is_empty() {
        let mut of = Of::new();
        for (screen, state) in &looks {
            // A screen named as a variant is the gap, whatever its states.
            let whole = looks.contains(&(screen.clone(), None));
            let states = of.entry(screen.clone()).or_default();
            states.extend(state.clone().filter(|_| !whole));
        }
        let fix = format!(
            "in the test that draws them, name each by the screen and state it shows, put the language, appearance, size or text size in its `variants`, and write it at a new path; one that only looks like a variant is excused under `no_variant` in {EXCUSES}"
        );
        let summary =
            "a language, an appearance, a size or a text size named as a screen or state, in";
        gaps.push(Gap::new(Kind::VariantInName, summary, of, fix));
    }
    match &declared.flows {
        None if !pictures.is_empty() => {
            let summary = format!("the project has pictures and no {FLOWS}");
            let fix = format!("work out what its users do and write {FLOWS}");
            gaps.push(Gap::new(Kind::NoFlowFile, &summary, Of::new(), fix));
        }
        None => {}
        Some(flows) => {
            let steps: BTreeSet<(&str, &str)> = (flows.iter())
                .flat_map(|flow| &flow.steps)
                .map(|step| (step.screen.as_str(), step.state.as_str()))
                .collect();
            let mut unplaced = Of::new();
            for (screen, states) in &states {
                let placed = steps.iter().any(|(of, _)| of == screen)
                    || excused(&excuses.no_flow, screen, None)
                    // Once it is named as its own screen it has a place to find.
                    || looks.contains(&((*screen).to_owned(), None));
                if !placed {
                    let states = states.iter().map(|state| (*state).to_owned());
                    unplaced.insert((*screen).to_owned(), states.collect());
                }
            }
            if !unplaced.is_empty() {
                let fix = format!(
                    "give each a step in the flow a user reaches it by, or a flow of its own; only one no user comes to is excused, under `no_flow` in {EXCUSES}"
                );
                let summary = "screens in no flow";
                gaps.push(Gap::new(Kind::ScreenInNoFlow, summary, unplaced, fix));
            }
            let mut undrawn = Of::new();
            for (screen, state) in steps {
                if !states.get(screen).is_some_and(|all| all.contains(state)) {
                    let states = undrawn.entry(screen.to_owned()).or_default();
                    states.push(state.to_owned());
                }
            }
            if !undrawn.is_empty() {
                let fix = String::from(
                    "write a screenshot test that draws each, or give the step the name its picture has; remove a step only when the product has no such step",
                );
                let summary = "steps no picture shows, on the screens";
                gaps.push(Gap::new(Kind::StepWithoutPicture, summary, undrawn, fix));
            }
            if !flows.is_empty() {
                gaps.extend(labels(declared.language.as_deref(), chosen));
            }
        }
    }
    gaps.extend(stale(declared, &states));
    gaps
}

/// The gap of labels written in `language`, when it is not the one wanted of
/// a person who chose `chosen`. With none chosen any language declared will
/// do: the repo's other hosts may have chosen it.
fn labels(language: Option<&str>, chosen: &[String]) -> Option<Gap> {
    let wanted = wanted(chosen);
    let summary = match language {
        Some(language) if chosen.is_empty() || within(language, wanted) => return None,
        Some(language) => format!("the labels of {FLOWS} are in `{language}`, not in `{wanted}`"),
        None => format!("{FLOWS} does not say its labels are in `{wanted}`"),
    };
    let fix = format!(
        "write each flow's and step's name and description in `{wanted}`, and `\"language\": \"{wanted}\"`, or a narrower tag, beside `version`; leave `screen` and `state` as they are; where a tool writes the file, in what it writes it from"
    );
    Some(Gap::new(Kind::LabelLanguage, &summary, Of::new(), fix))
}

/// The gap of the excuses of `declared` that give no reason, or whose screen
/// or state is none of `states`, those drawn.
fn stale(declared: &Declared, states: &BTreeMap<&str, BTreeSet<&str>>) -> Option<Gap> {
    let stands = |excuse: &Excuse| {
        let drawn = (states.get(excuse.screen.as_str()))
            .is_some_and(|all| (excuse.state.as_deref()).is_none_or(|state| all.contains(state)));
        drawn && !excuse.reason.trim().is_empty()
    };
    let excuses = &declared.excuses;
    let mut of = Of::new();
    for excuse in excuses.no_flow.iter().chain(&excuses.no_variant) {
        if !stands(excuse) {
            let states = of.entry(excuse.screen.clone()).or_default();
            states.extend(excuse.state.clone());
        }
    }
    let fix = format!(
        "in {EXCUSES}, give each its `reason`, and remove one whose screen or state no picture shows any more"
    );
    let summary = "excuses with no reason, or of what is gone, of";
    (!of.is_empty()).then(|| Gap::new(Kind::BadExcuse, summary, of, fix))
}

/// What `next` is asked: the gaps of `project`, whose repo declares
/// `declared`; `all` of them, or the first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Asked {
    /// As `add` answers it.
    pub project: String,
    pub declared: Declared,
    pub all: bool,
}

/// `next`'s answer, as factorium's idle runs read it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Next {
    pub by: String,
    pub project: String,
    /// How many things each kind of gap is of.
    pub counts: BTreeMap<Kind, usize>,
    pub tasks: Vec<Task>,
    pub next: String,
}

/// A gap as a task for an agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub kind: Kind,
    pub summary: String,
    /// The file to write; of pictures to name, the directories they are in.
    pub files: Vec<String>,
    pub steps: String,
    pub accept: String,
    /// What the gap is of.
    pub evidence: Of,
}

/// `next`'s answer to `asked`, whose project draws `pictures`.
pub fn next(asked: &Asked, pictures: &[Drawn], chosen: &[String]) -> Next {
    let gaps = gaps(pictures, &asked.declared, chosen);
    let counts = gaps.iter().map(|gap| (gap.kind, gap.count())).collect();
    let most = if asked.all { gaps.len() } else { 1 };
    let tasks: Vec<Task> = (gaps.into_iter().take(most))
        .map(|gap| task(gap, pictures))
        .collect();
    let next = match tasks.is_empty() {
        true => "nothing to do: the project has no gap",
        false => "do each task by its steps, then check its accept and commit",
    };
    Next {
        by: format!("{BINARY} {VERSION}"),
        project: asked.project.clone(),
        counts,
        tasks,
        next: next.to_owned(),
    }
}

/// `gap`, of a project that draws `pictures`, as a task.
fn task(gap: Gap, pictures: &[Drawn]) -> Task {
    let files = match gap.kind {
        Kind::UnnamedPictures => gap.of.keys().cloned().collect(),
        Kind::VariantInName => {
            let mut directories = BTreeSet::new();
            for picture in pictures {
                let of = (picture.shows.as_ref()).and_then(|(screen, state)| {
                    let states = gap.of.get(screen)?;
                    (states.is_empty() || states.contains(state)).then_some(())
                });
                if of.is_some() {
                    directories.insert(directory(&picture.path).to_owned());
                }
            }
            directories.into_iter().collect()
        }
        Kind::BadExcuse => vec![EXCUSES.to_owned()],
        _ => vec![FLOWS.to_owned()],
    };
    let kind = serde_json::to_value(gap.kind).unwrap_or_default();
    let kind = kind.as_str().unwrap_or_default();
    Task {
        accept: format!(
            "with the screenshot tests run, `{BINARY} add --dry-run <the directory they draw into>` answers no gap of the kind `{kind}`"
        ),
        kind: gap.kind,
        summary: gap.summary,
        files,
        steps: gap.fix,
        evidence: gap.of,
    }
}
