//! The desk (ADR 0021, ADR 0026): `serve`'s one page, one project's list, a
//! flow's steps and one picture in one window. What a card (ADR 0017) lays on
//! it: its steps in order, each step's states, each state's pictures, the one
//! shown first, and where it lies in the list and for which picture; and
//! what is no card, the text items and the clashes. A project's name there,
//! short.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::alignment::{Alignment, Group, Level, Mark, SAID, differs};
use crate::card::{file, words};
use crate::deleted::{Count, Deleted, DeletedPicture, Gone};
use crate::difference::{Area, Difference};
use crate::display::{Display, beyond};
use crate::language::Languages;
use crate::view::{
    Awaited, Compared, Gathers, Picture, Project, ReviewRow, ScreenState, Shown, TextShown,
    Variant, Version,
};
use crate::{Change, Clash};

/// `serve`'s one page: every project for the switcher, and the one open,
/// its cards laid out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Desk {
    /// Every project of the store, as the switcher lists them ([`switched`]).
    pub projects: Vec<Switched>,
    /// The languages shown, and those the open project's pictures offer;
    /// left out when none names one.
    #[serde(default, skip_serializing_if = "Languages::is_empty")]
    pub languages: Languages,
    /// The width and the appearance shown (ADR 0025), and the desk's own
    /// theme (ADR 0030) and language (ADR 0031).
    pub display: Display,
    /// The words of each level and mark of an alignment ([`said`]).
    pub said: BTreeMap<String, String>,
    /// The project open; left out when the store holds none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open: Option<Desked>,
}

/// The words of each level and mark of an alignment, by its name: what a
/// dot is titled.
pub fn said() -> BTreeMap<String, String> {
    let mut said = BTreeMap::new();
    for (name, words) in SAID {
        said.insert(name.to_owned(), words.to_owned());
    }
    said
}

/// A project in the switcher: its short name ([`short`]), and what is new
/// in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Switched {
    #[serde(flatten)]
    pub project: Project,
    pub name: String,
    pub news: News,
}

/// What is new to the person in a project.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct News {
    /// Reviews an agent waits on (ADR 0005).
    pub awaited: u32,
    /// Text items no review judged yet (ADR 0013).
    pub texts: u32,
    /// Pictures whose comments were acted on, not looked at since (ADR
    /// 0026).
    pub acted: u32,
    /// Pictures changed visibly since the person looked.
    pub changed: u32,
    /// The first group a card of it lies in.
    #[serde(skip)]
    pub group: Group,
}

impl News {
    /// Counts one more picture, of `alignment`.
    pub fn add(&mut self, alignment: &Alignment) {
        let count = match alignment.mark {
            Some(Mark::Acted) => &mut self.acted,
            Some(Mark::Changed) => &mut self.changed,
            None => return,
        };
        *count = count.saturating_add(1);
    }

    /// Whether there is any.
    pub fn any(&self) -> bool {
        self.awaited > 0 || self.texts > 0 || self.acted > 0 || self.changed > 0
    }

    /// Where it puts its project in the switcher, the first first: as the
    /// list of one orders what it holds.
    fn rank(&self) -> (bool, bool, Group) {
        (self.awaited == 0, self.texts == 0, self.group)
    }
}

/// `projects` as the switcher lists them: by what each holds, in the order
/// of the list of one, a review an agent waits on before all; then by name.
pub fn switched(mut projects: Vec<Switched>) -> Vec<Switched> {
    projects.sort_by(|a, b| {
        let rank = a.news.rank().cmp(&b.news.rank());
        rank.then_with(|| a.name.cmp(&b.name))
    });
    projects
}

/// The project open on the desk: its id, its cards, and what is beside
/// them; or, of it, one batch's pictures and clashes alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Desked {
    pub project: i64,
    /// The batch shown of it; left out for the whole project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch: Option<Batched>,
    /// The reviews agents wait on, the first first.
    pub awaited: Vec<Awaited>,
    /// The reviews that were not delivered, the first first: the project's,
    /// and those that name none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub undelivered: Vec<ReviewRow>,
    /// By group, a batch's not; within one, each flow, in the flow file's order; then each
    /// screen in no flow, by name; then each directory of pictures no
    /// manifest named, by name ([`crate::card`]).
    pub cards: Vec<Laid>,
    /// The text items waiting (ADR 0013), the one waiting longest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub texts: Vec<TextShown>,
    /// How many text items were judged.
    #[serde(default, skip_serializing_if = "none")]
    pub judged: u32,
    /// The pictures that are a clash (ADR 0010), the first first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clashes: Vec<Clashing>,
    /// What the commits say changed in a picture since its baseline (ADR
    /// 0029), by its image; one they say nothing of left out.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub changes: BTreeMap<i64, Vec<String>>,
    /// How much of it is deleted ([`went`]).
    pub deleted: Count,
}

/// The one batch the desk shows: whose it is, where it came from, and how
/// much of it is shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Batched {
    pub id: i64,
    /// The review of it an agent waits on (ADR 0005): only while one does is
    /// a picture given a verdict.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<i64>,
    pub submitter: String,
    pub branch: Option<String>,
    pub commit: Option<String>,
    /// When it was submitted, in seconds since the epoch.
    pub created_at: i64,
    /// How many of its pictures it did not change.
    pub unchanged: u32,
    /// Whether those are shown too.
    pub all: bool,
}

/// Whether `count` is none, left out of a view.
fn none(count: &u32) -> bool {
    *count == 0
}

/// What is deleted (ADR 0016), as the desk lays it: a flow with the steps
/// that went, or one picture as its only step. It stands nowhere: no
/// alignment, no group.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Went {
    /// What its address names it by.
    pub key: String,
    pub name: String,
    pub description: String,
    pub steps: Vec<Placed>,
    #[serde(flatten)]
    pub gone: Gone,
}

/// What is `deleted` of a project, in its order: each flow, then each
/// picture.
pub fn went(deleted: &Deleted) -> Vec<Went> {
    let mut all = Vec::new();
    for entry in &deleted.flows {
        let mut steps = Vec::new();
        for (at, step) in entry.flow.steps.iter().enumerate() {
            let mut pictures = Vec::new();
            if let Picture::Latest { latest } = &step.picture {
                for one in std::iter::once(&latest.variant).chain(&latest.beside) {
                    pictures.push(pic(&one.shown, &values(&one.variant), &Stands::new()));
                }
            }
            let state = Drawn {
                state: words(&step.step.state),
                only: None,
                pictures,
                folded: Vec::new(),
            };
            steps.push(Placed {
                number: Some(at.saturating_add(1)),
                name: step.step.name.clone(),
                description: step.step.description.clone(),
                gap: state.pictures.is_empty(),
                states: vec![state],
            });
        }
        all.push(Went {
            key: format!("gone:{}:{}", entry.gone.dropped.batch, entry.flow.name),
            name: entry.flow.name.clone(),
            description: String::from(if entry.whole {
                "The flow is deleted"
            } else {
                "Only these steps are deleted: the flow stays"
            }),
            steps,
            gone: entry.gone.clone(),
        });
    }
    for screen in &deleted.screens {
        for state in &screen.states {
            for picture in &state.pictures {
                let (on, name) = (words(&screen.screen), words(&state.state));
                all.push(picture_went(picture, name, on));
            }
        }
    }
    for directory in &deleted.directories {
        for picture in &directory.pictures {
            let name = file(&picture.path).to_owned();
            all.push(picture_went(picture, name, directory.directory.clone()));
        }
    }
    all
}

/// `picture`, deleted, called `name`, found on `place`, its screen or its
/// directory.
fn picture_went(picture: &DeletedPicture, name: String, place: String) -> Went {
    let variant = values(&picture.variant);
    let shown = Shown {
        image: picture.image,
        path: picture.path.clone(),
        compared: Compared {
            version: picture.version.clone(),
            baseline: None,
            difference: None,
        },
    };
    Went {
        key: format!("gone:{}", picture.image),
        name: name.clone(),
        description: match (place.is_empty(), variant.is_empty()) {
            (false, false) => format!("{place}, {variant}"),
            (true, _) => variant.clone(),
            (_, true) => place,
        },
        steps: vec![Placed {
            number: None,
            name: name.clone(),
            description: String::new(),
            gap: false,
            states: vec![Drawn {
                state: name,
                only: None,
                pictures: vec![pic(&shown, &variant, &Stands::new())],
                folded: Vec::new(),
            }],
        }],
        gone: picture.gone.clone(),
    }
}

/// A clash: the picture, beside the one at its path it is measured against,
/// the variant set of each, and since when it is one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clashing {
    #[serde(flatten)]
    pub clash: Clash,
    /// When the first of its versions after the latest one judged was
    /// made, in seconds since the epoch.
    pub since: i64,
    #[serde(flatten)]
    pub pic: Pic,
}

/// `shown`, whose variant sets are `clash`, since `since`.
pub fn clashing(shown: &Shown, clash: Clash, since: i64) -> Clashing {
    Clashing {
        pic: pic(shown, &values(&clash.variants), &Stands::new()),
        clash,
        since,
    }
}

/// One card as the desk lays it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Laid {
    /// What its address names it by: its kind and name, `flow:Sign in`.
    pub key: String,
    /// `flow`, `screen` or `directory`.
    pub kind: String,
    pub name: String,
    pub description: String,
    pub group: Group,
    /// Its steps in order: a flow's, a screen's states, a directory's
    /// pictures.
    pub steps: Vec<Placed>,
    /// The picture that put it in its group ([`group`]): the list shows it,
    /// and the card opens on it; none when no test draws any of it.
    pub telling: Option<Telling>,
}

/// A step on the desk: its number in a flow, its name and description,
/// and its states, the step's own first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placed {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<usize>,
    pub name: String,
    pub description: String,
    /// Whether no test draws the step itself: its states are others of its
    /// screen, or none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gap: bool,
    pub states: Vec<Drawn>,
}

/// A state of a step: its name in words, the width or the
/// appearance not chosen it is only drawn in, "dark" (ADR 0025), the
/// pictures shown of it, the first first, and those in a language not
/// chosen, folded (ADR 0012).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drawn {
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only: Option<String>,
    pub pictures: Vec<Pic>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folded: Vec<Pic>,
}

/// One picture: the version shown, its baseline, and its alignment (ADR
/// 0026); of one marked, what the desk says of how much it changed and the
/// box it outlines (ADR 0020), as far as is known.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pic {
    pub image: i64,
    pub path: String,
    /// Its variant's values, `ja, large`, but the width and the appearance
    /// the desk chooses by ([`beyond`]); a clash's whole. Empty for none.
    pub variant: String,
    pub version: Version,
    pub baseline: Option<Version>,
    pub alignment: Alignment,
    /// Its alignment once it is looked at.
    pub looked: Alignment,
    /// What the batch shown did to it, which stands in its alignment's
    /// place; left out on a whole project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Change>,
    /// Whether no eye finds it different from its baseline.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unseen: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<Area>,
    /// How many of its pixels differ visibly from its baseline's, when
    /// that is known: what [`group`] weighs.
    #[serde(skip)]
    pub seen: Option<u64>,
}

/// How a picture stands: its alignment, and what that is once it is looked
/// at; of a batch's, what the batch did to it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stand {
    pub alignment: Alignment,
    pub looked: Alignment,
    pub outcome: Option<Change>,
}

/// How each image stands, by its id.
pub type Stands = BTreeMap<i64, Stand>;

/// The picture that tells a card apart: the one of index `picture` of state
/// `state` of step `step`, around `area` when it has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Telling {
    pub step: usize,
    pub state: usize,
    pub picture: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<Area>,
}

/// What the card of the pictures at the repo's root is called.
pub const ROOT: &str = "(the repo's root)";

/// What a card that is no flow is described as: a screen's, a directory's.
pub const SCREEN: &str = "A screen in no flow";
pub const DIRECTORY: &str = "Pictures no manifest named";

/// A card's kind (`flow`, `screen`, `directory`), name and description.
fn named(gathers: &Gathers) -> (&'static str, &str, &str) {
    match gathers {
        Gathers::Flow { flow } => ("flow", &flow.name, &flow.description),
        Gathers::Screen { screen } => ("screen", &screen.screen, SCREEN),
        Gathers::Directory { directory } => (
            "directory",
            match directory.directory.as_str() {
                "" => ROOT,
                name => name,
            },
            DIRECTORY,
        ),
    }
}

/// What the card of kind `kind` named `name` is addressed by.
pub fn key(kind: &str, name: &str) -> String {
    format!("{kind}:{name}")
}

/// The card that `gathers` laid on the desk, which shows what `display` chooses, each of its
/// pictures as it `stands`.
pub fn laid(gathers: &Gathers, display: Display, stands: &Stands) -> Laid {
    let steps = match gathers {
        Gathers::Flow { flow } => {
            let mut steps = Vec::new();
            for (at, step) in flow.steps.iter().enumerate() {
                let mut states = Vec::new();
                let mut gap = true;
                if let Picture::Rendered { rendered } = &step.picture {
                    states.push(drawn(rendered, display, stands));
                    gap = false;
                }
                for other in &step.others {
                    states.push(drawn(other, display, stands));
                }
                steps.push(Placed {
                    number: Some(at.saturating_add(1)),
                    name: step.step.name.clone(),
                    description: step.step.description.clone(),
                    gap,
                    states,
                });
            }
            steps
        }
        Gathers::Screen { screen } => {
            let mut steps = Vec::new();
            for state in &screen.states {
                steps.push(Placed {
                    number: None,
                    name: words(&state.state),
                    description: String::new(),
                    gap: false,
                    states: vec![drawn(state, display, stands)],
                });
            }
            steps
        }
        Gathers::Directory { directory } => {
            let mut steps = Vec::new();
            for shown in &directory.images {
                let file = file(&shown.path).to_owned();
                steps.push(Placed {
                    number: None,
                    name: file.clone(),
                    description: String::new(),
                    gap: false,
                    states: vec![Drawn {
                        state: file,
                        only: None,
                        pictures: vec![pic(shown, "", stands)],
                        folded: Vec::new(),
                    }],
                });
            }
            steps
        }
    };
    let (kind, name, description) = named(gathers);
    let (group, telling) = group(&steps);
    Laid {
        key: key(kind, name),
        kind: kind.to_owned(),
        name: name.to_owned(),
        description: description.to_owned(),
        group,
        steps,
        telling,
    }
}

/// `card`, of a batch: without the steps the batch drew nothing of, the
/// others keeping their numbers; one it drew only another state of is called
/// by that state too.
pub fn narrowed(mut card: Laid) -> Laid {
    let mut steps = Vec::new();
    for mut step in card.steps {
        let Some(first) = step.states.first() else {
            continue;
        };
        if step.gap {
            step.name = format!("{}, {}", step.name, first.state);
            step.gap = false;
        }
        steps.push(step);
    }
    (card.group, card.telling) = group(&steps);
    card.steps = steps;
    card
}

/// `state` on the desk: its representative first, then those shown beside
/// it, then the others not folded; the folded apart.
fn drawn(state: &ScreenState, display: Display, stands: &Stands) -> Drawn {
    let mut order: Vec<usize> = Vec::new();
    order.push(state.representative);
    for beside in &state.beside {
        if !order.contains(beside) {
            order.push(*beside);
        }
    }
    for (at, _) in state.variants.iter().enumerate() {
        if !order.contains(&at) && !state.folded.contains(&at) {
            order.push(at);
        }
    }
    let told = |one: &Variant| pic(&one.shown, &beyond(&one.variant).join(", "), stands);
    let mut pictures = Vec::new();
    for at in order {
        if let Some(variant) = state.variants.get(at) {
            pictures.push(told(variant));
        }
    }
    let mut folded = Vec::new();
    for at in &state.folded {
        if let Some(variant) = state.variants.get(*at)
            && *at != state.representative
        {
            folded.push(told(variant));
        }
    }
    Drawn {
        state: words(&state.state),
        // Each picture here is as far from what is chosen as any other.
        only: (state.variants.get(state.representative))
            .and_then(|shown| display.astray(&shown.variant).said()),
        pictures,
        folded,
    }
}

/// A variant's values, in its dimensions' order: `ja, dark`.
fn values(variant: &BTreeMap<String, String>) -> String {
    let values: Vec<&str> = variant.values().map(String::as_str).collect();
    values.join(", ")
}

/// `shown` in its variant `variant`, as the desk shows it.
fn pic(shown: &Shown, variant: &str, stands: &Stands) -> Pic {
    let Compared {
        version,
        baseline,
        difference,
    } = &shown.compared;
    let Stand {
        alignment,
        looked,
        outcome,
    } = stands.get(&shown.image).copied().unwrap_or_default();
    let changed = alignment.mark.is_some() || outcome == Some(Change::Changed);
    let size = (version.width, version.height);
    Pic {
        image: shown.image,
        path: shown.path.clone(),
        variant: variant.to_owned(),
        version: version.clone(),
        baseline: baseline.clone(),
        alignment,
        looked,
        outcome,
        unseen: baseline.is_some() && !differs(&shown.compared),
        said: difference.filter(|_| changed).map(|known| known.said(size)),
        outline: difference
            .filter(|_| changed)
            .and_then(|known| known.outline(size)),
        seen: match difference {
            Some(Difference::Seen { pixels, .. }) if changed => Some(*pixels),
            _ => None,
        },
    }
}

/// The group a card of `steps` lies in, and the picture that put it there:
/// the first whose comments were acted on; else the one changed most to the
/// eye since the person looked, around where; of any state. Then only each
/// step's main picture counts, its own state's first: the first never looked
/// at; else the first not aligned; else, with every step aligned, the first.
/// A step no test draws is neither, and holds no card back; a card with no
/// picture that counts is among those looked at.
pub fn group(steps: &[Placed]) -> (Group, Option<Telling>) {
    let mut telling: Option<Telling> = None;
    let mut held: Option<Group> = None;
    let mut most = 0;
    for (step, placed) in steps.iter().enumerate() {
        for (state, drawn) in placed.states.iter().enumerate() {
            for (picture, pic) in drawn.pictures.iter().enumerate() {
                let group = puts(pic, !placed.gap && state == 0 && picture == 0);
                let pixels = pic.seen.unwrap_or(0);
                let first = match held {
                    None => group.is_some() || telling.is_none(),
                    Some(held) => group.is_some_and(|group| {
                        group < held || (group == held && group == Group::Changed && pixels > most)
                    }),
                };
                if first {
                    held = group;
                    most = pixels;
                    telling = Some(Telling {
                        step,
                        state,
                        picture,
                        area: pic.outline,
                    });
                }
            }
        }
    }
    (held.unwrap_or(Group::Looked), telling)
}

/// The group `pic` puts its card in, `main` when it is a step's main picture;
/// none when it does not count.
fn puts(pic: &Pic, main: bool) -> Option<Group> {
    let own = match pic.alignment.level {
        Level::Never => Group::Never,
        Level::Looked | Level::Commented => Group::Looked,
        Level::Aligned => Group::Aligned,
    };
    if pic.outcome == Some(Change::Changed) {
        return Some(Group::Changed);
    }
    match pic.alignment.mark {
        Some(Mark::Acted) => Some(Group::Acted),
        Some(Mark::Changed) => Some(Group::Changed),
        None => main.then_some(own),
    }
}

/// Each of `projects`, an origin `host/owner/repo`, by its repo's name
/// alone, `owner/repo` where another of them has that name too.
pub fn short(projects: &[&str]) -> Vec<String> {
    let mut names = Vec::new();
    for project in projects {
        let (owner, repo) = owner_and_repo(project);
        let shared =
            (projects.iter()).any(|other| other != project && owner_and_repo(other).1 == repo);
        names.push(match (shared, owner) {
            (true, Some(owner)) => format!("{owner}/{repo}"),
            _ => repo.to_owned(),
        });
    }
    names
}

/// The owner and the repo an origin `host/owner/repo` names; the whole
/// its repo when it has no `/`.
fn owner_and_repo(origin: &str) -> (Option<&str>, &str) {
    match origin.rsplit_once('/') {
        Some((head, repo)) => (
            Some(head.rsplit_once('/').map_or(head, |(_, owner)| owner)),
            repo,
        ),
        None => (None, origin),
    }
}
