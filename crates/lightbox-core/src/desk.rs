//! The desk (ADR 0021): `serve`'s first page, the list of what waits, a
//! flow's steps and one picture in one window. What a card (ADR 0017) lays on
//! it: its steps in order, each step's states, each state's pictures, the one
//! shown first, and the picture that tells the card apart in the list; and
//! what is no card, the text items and the clashes. A project's name there,
//! short.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::alignment::{Alignment, Mark, SAID, differs};
use crate::card::{file, words};
use crate::deleted::Count;
use crate::difference::{Area, Difference};
use crate::display::{Display, beyond};
use crate::language::Languages;
use crate::view::{
    Awaited, Card, Compared, Gathers, Passes, Picture, Project, ReviewRow, ScreenState, Shown,
    Tally, TextShown, Variant, Version,
};
use crate::{Change, Clash};

/// `serve`'s first page: every project for the switcher, and the one open,
/// its cards laid out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Desk {
    /// Every project of the store, as the switcher lists them ([`switched`]).
    pub projects: Vec<Switched>,
    /// The languages shown, and those the open project's pictures offer;
    /// left out when none names one.
    #[serde(default, skip_serializing_if = "Languages::is_empty")]
    pub languages: Languages,
    /// The width and the appearance shown (ADR 0025).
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
        *self != News::default()
    }

    /// Where it puts its project in the switcher: the first first.
    fn rank(&self) -> u8 {
        match self {
            News { awaited: 1.., .. } => 0,
            News { texts: 1.., .. } => 1,
            News { acted: 1.., .. } => 2,
            News { changed: 1.., .. } => 3,
            _ => 4,
        }
    }
}

/// `projects` as the switcher lists them: those with something new first, a
/// review an agent waits on before all; then by name.
pub fn switched(mut projects: Vec<Switched>) -> Vec<Switched> {
    projects.sort_by(|a, b| {
        let rank = a.news.rank().cmp(&b.news.rank());
        rank.then_with(|| a.name.cmp(&b.name))
    });
    projects
}

/// The project open on the desk: its id, its cards, and what is beside
/// them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Desked {
    pub project: i64,
    /// The reviews agents wait on, the first first.
    pub awaited: Vec<Awaited>,
    /// The reviews that were not delivered, the first first: the project's,
    /// and those that name none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub undelivered: Vec<ReviewRow>,
    /// Each flow, in the flow file's order; then each screen in no flow, by
    /// name; then each directory of pictures no manifest named, by name
    /// ([`crate::card`]).
    pub cards: Vec<Laid>,
    /// The text items waiting (ADR 0013), the one waiting longest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub texts: Vec<TextShown>,
    /// The pictures waiting that were a clash (ADR 0010), the one waiting
    /// longest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clashes: Vec<Clashing>,
    /// How much its Deleted page lists.
    pub deleted: Count,
}

/// A clash waiting: the picture, beside the one at its path it is measured
/// against, the variant set of each, and since when it waits.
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

/// `shown`, whose variant sets are `clash`, waiting since `since`.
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
    pub tally: Tally,
    /// Its steps in order: a flow's, a screen's states, a directory's
    /// pictures.
    pub steps: Vec<Placed>,
    /// The picture the list shows of it ([`telling`]).
    pub telling: Option<Telling>,
    /// What its press passes (ADR 0018).
    pub passes: Vec<Passes>,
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

/// A state of a step: its name in words, what waits of it, the width or the
/// appearance not chosen it is only drawn in, "dark" (ADR 0025), the
/// pictures shown of it, the first first, and those in a language not
/// chosen, folded (ADR 0012).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drawn {
    pub state: String,
    pub outcome: Change,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only: Option<String>,
    pub pictures: Vec<Pic>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folded: Vec<Pic>,
}

/// One picture: the version shown, its baseline, and its alignment (ADR
/// 0026); of one marked, what the pages say of how much it changed and the
/// box they outline (ADR 0020), as far as is known.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pic {
    pub image: i64,
    pub path: String,
    /// Its variant's values, `ja, large`, but the width and the appearance
    /// the desk chooses by ([`beyond`]); a clash's whole. Empty for none.
    pub variant: String,
    pub outcome: Change,
    pub version: Version,
    pub baseline: Option<Version>,
    pub alignment: Alignment,
    /// Its alignment once it is looked at.
    pub looked: Alignment,
    /// Whether no eye finds it different from its baseline.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unseen: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<Area>,
    /// How many of its pixels differ visibly from its baseline's, when
    /// that is known: what [`telling`] weighs.
    #[serde(skip)]
    pub seen: Option<u64>,
}

/// Each image's alignment, by its id, and what it is once looked at.
pub type Stands = BTreeMap<i64, (Alignment, Alignment)>;

/// The picture that tells a card apart: the first picture of state
/// `state` of step `step`, around `area` when it has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Telling {
    pub step: usize,
    pub state: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<Area>,
}

/// A card's kind (`flow`, `screen`, `directory`), name and description.
fn named(gathers: &Gathers) -> (&'static str, &str, &str) {
    match gathers {
        Gathers::Flow { flow } => ("flow", &flow.name, &flow.description),
        Gathers::Screen { screen } => ("screen", &screen.screen, "A screen in no flow"),
        Gathers::Directory { directory } => (
            "directory",
            match directory.directory.as_str() {
                "" => "(the repo's root)",
                name => name,
            },
            "Pictures no manifest named",
        ),
    }
}

/// What the card of kind `kind` named `name` is addressed by.
pub fn key(kind: &str, name: &str) -> String {
    format!("{kind}:{name}")
}

/// `card` laid on the desk, which shows what `display` chooses, each of its
/// pictures as it `stands`.
pub fn laid(card: &Card, display: Display, stands: &Stands) -> Laid {
    let steps = match &card.gathers {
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
                        outcome: shown.outcome,
                        only: None,
                        pictures: vec![pic(shown, "", stands)],
                        folded: Vec::new(),
                    }],
                });
            }
            steps
        }
    };
    let (kind, name, description) = named(&card.gathers);
    let telling = telling(&steps, card.cover);
    Laid {
        key: key(kind, name),
        kind: kind.to_owned(),
        name: name.to_owned(),
        description: description.to_owned(),
        tally: card.tally,
        steps,
        telling,
        passes: card.passes.clone(),
    }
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
        outcome: state.outcome,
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
    let (alignment, looked) = stands.get(&shown.image).copied().unwrap_or_default();
    let changed = alignment.mark.is_some();
    let size = (version.width, version.height);
    Pic {
        image: shown.image,
        path: shown.path.clone(),
        variant: variant.to_owned(),
        outcome: shown.outcome,
        version: version.clone(),
        baseline: baseline.clone(),
        alignment,
        looked,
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

/// The picture that tells a card of `steps` apart, whose cover is the
/// step `cover` (ADR 0017): the first picture of a state whose change is
/// the largest an eye can find, around the box it changed in when that is
/// not most of it; with none, the cover's first picture whole; none when
/// it has no picture.
pub fn telling(steps: &[Placed], cover: usize) -> Option<Telling> {
    let mut best: Option<(u64, Telling)> = None;
    for (step, placed) in steps.iter().enumerate() {
        for (state, drawn) in placed.states.iter().enumerate() {
            if let Some(first) = drawn.pictures.first()
                && let Some(pixels) = first.seen
                && best.as_ref().is_none_or(|(most, _)| pixels > *most)
            {
                let area = first.outline;
                best = Some((pixels, Telling { step, state, area }));
            }
        }
    }
    if let Some((_, told)) = best {
        return Some(told);
    }
    let pictured = |placed: &Placed| {
        placed
            .states
            .first()
            .is_some_and(|drawn| !drawn.pictures.is_empty())
    };
    let step = match steps.get(cover) {
        Some(placed) if pictured(placed) => cover,
        _ => steps.iter().position(pictured)?,
    };
    Some(Telling {
        step,
        state: 0,
        area: None,
    })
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
