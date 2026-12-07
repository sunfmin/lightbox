//! The desk (ADR 0021): `serve`'s first page, the list of what waits, a
//! flow's steps and one picture in one window. What a card of a project's
//! inbox (ADR 0017) lays on it: its steps in order, each step's states, each
//! state's pictures, the one shown first, and the picture that tells the card
//! apart in the list. A project's name there, short.

use serde::{Deserialize, Serialize};

use crate::Change;
use crate::card::words;
use crate::difference::{Area, Difference};
use crate::view::{
    Card, Compared, Gathers, Inbox, Passes, Picture, ScreenState, Shown, Tally, Version,
};

/// `serve`'s first page: `lightbox inbox`'s answer, and each of its
/// projects, in its order, its cards laid out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Desk {
    #[serde(flatten)]
    pub inbox: Inbox,
    pub desk: Vec<Desked>,
}

/// A project on the desk: its id, its short name ([`short`]), and its cards.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Desked {
    pub project: i64,
    pub name: String,
    pub cards: Vec<Laid>,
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
/// and its states, the step's own first; none for a step no test draws.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placed {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<usize>,
    pub name: String,
    pub description: String,
    pub states: Vec<Drawn>,
}

/// A state of a step: its name in words, what waits of it, the pictures
/// shown of it, the first first, and those in a language not chosen,
/// folded (ADR 0012).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drawn {
    pub state: String,
    pub outcome: Change,
    pub pictures: Vec<Pic>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folded: Vec<Pic>,
}

/// One picture: the version shown, its baseline, what the pages say of
/// how much it changed and the box they outline (ADR 0020), as far as is
/// known.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pic {
    pub image: i64,
    pub path: String,
    /// Its variant's values, `ja, dark`; empty for none.
    pub variant: String,
    pub outcome: Change,
    pub version: Version,
    pub baseline: Option<Version>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<Area>,
    /// How many of its pixels differ visibly from its baseline's, when
    /// that is known: what [`telling`] weighs.
    #[serde(skip)]
    pub seen: Option<u64>,
}

/// The picture that tells a card apart: the first picture of state
/// `state` of step `step`, around `area` when it has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Telling {
    pub step: usize,
    pub state: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<Area>,
}

/// `card` laid on the desk.
pub fn laid(card: &Card) -> Laid {
    let (kind, name, description, steps) = match &card.gathers {
        Gathers::Flow { flow } => {
            let mut steps = Vec::new();
            let mut number: usize = 0;
            for step in &flow.steps {
                number = number.saturating_add(1);
                let mut states = Vec::new();
                if let Picture::Rendered { rendered } = &step.picture {
                    states.push(drawn(rendered));
                }
                for other in &step.others {
                    states.push(drawn(other));
                }
                steps.push(Placed {
                    number: Some(number),
                    name: step.step.name.clone(),
                    description: step.step.description.clone(),
                    states,
                });
            }
            ("flow", flow.name.clone(), flow.description.clone(), steps)
        }
        Gathers::Screen { screen } => {
            let mut steps = Vec::new();
            for state in &screen.states {
                steps.push(Placed {
                    number: None,
                    name: words(&state.state),
                    description: String::new(),
                    states: vec![drawn(state)],
                });
            }
            let name = screen.screen.clone();
            ("screen", name, String::from("A screen in no flow"), steps)
        }
        Gathers::Directory { directory } => {
            let mut steps = Vec::new();
            for shown in &directory.images {
                let file = match shown.path.rsplit_once('/') {
                    Some((_, file)) => file.to_owned(),
                    None => shown.path.clone(),
                };
                steps.push(Placed {
                    number: None,
                    name: file.clone(),
                    description: String::new(),
                    states: vec![Drawn {
                        state: file,
                        outcome: shown.outcome,
                        pictures: vec![pic(shown, "")],
                        folded: Vec::new(),
                    }],
                });
            }
            let name = match directory.directory.as_str() {
                "" => String::from("(the repo's root)"),
                name => name.to_owned(),
            };
            (
                "directory",
                name,
                String::from("Pictures no manifest named"),
                steps,
            )
        }
    };
    let telling = telling(&steps, card.cover);
    Laid {
        key: format!("{kind}:{name}"),
        kind: kind.to_owned(),
        name,
        description,
        tally: card.tally,
        steps,
        telling,
        passes: card.passes.clone(),
    }
}

/// `state` on the desk: its representative first, then those shown beside
/// it, then the others not folded; the folded apart.
fn drawn(state: &ScreenState) -> Drawn {
    let mut order: Vec<usize> = Vec::new();
    order.push(state.representative);
    for beside in &state.beside {
        if !order.contains(beside) {
            order.push(*beside);
        }
    }
    let mut at: usize = 0;
    for _ in &state.variants {
        if !order.contains(&at) && !state.folded.contains(&at) {
            order.push(at);
        }
        at = at.saturating_add(1);
    }
    let mut pictures = Vec::new();
    for at in order {
        if let Some(variant) = state.variants.get(at) {
            pictures.push(pic(&variant.shown, &values(&variant.variant)));
        }
    }
    let mut folded = Vec::new();
    for at in &state.folded {
        if let Some(variant) = state.variants.get(*at)
            && *at != state.representative
        {
            folded.push(pic(&variant.shown, &values(&variant.variant)));
        }
    }
    Drawn {
        state: words(&state.state),
        outcome: state.outcome,
        pictures,
        folded,
    }
}

/// A variant's values, in its dimensions' order: `ja, dark`.
fn values(variant: &std::collections::BTreeMap<String, String>) -> String {
    let mut values = String::new();
    for value in variant.values() {
        if !values.is_empty() {
            values.push_str(", ");
        }
        values.push_str(value);
    }
    values
}

/// `shown` in its variant `variant`, as the desk shows it.
fn pic(shown: &Shown, variant: &str) -> Pic {
    let Compared {
        version,
        baseline,
        difference,
    } = &shown.compared;
    let changed = shown.outcome == Change::Changed;
    let size = (version.width, version.height);
    Pic {
        image: shown.image,
        path: shown.path.clone(),
        variant: variant.to_owned(),
        outcome: shown.outcome,
        version: version.clone(),
        baseline: baseline.clone(),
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
    let mut step: usize = 0;
    for placed in steps {
        let mut state: usize = 0;
        for drawn in &placed.states {
            if let Some(first) = drawn.pictures.first()
                && let Some(pixels) = first.seen
                && best.as_ref().is_none_or(|(most, _)| pixels > *most)
            {
                let area = first.outline;
                best = Some((pixels, Telling { step, state, area }));
            }
            state = state.saturating_add(1);
        }
        step = step.saturating_add(1);
    }
    if let Some((_, told)) = best {
        return Some(told);
    }
    let pictured = |at: usize| {
        steps.get(at).is_some_and(|placed| {
            placed
                .states
                .first()
                .is_some_and(|drawn| !drawn.pictures.is_empty())
        })
    };
    if pictured(cover) {
        return Some(Telling {
            step: cover,
            state: 0,
            area: None,
        });
    }
    let mut at: usize = 0;
    for _ in steps {
        if pictured(at) {
            return Some(Telling {
                step: at,
                state: 0,
                area: None,
            });
        }
        at = at.saturating_add(1);
    }
    None
}

/// Each of `projects`, an origin `host/owner/repo`, by its repo's name
/// alone, `owner/repo` where another of them has that name too.
pub fn short(projects: &[&str]) -> Vec<String> {
    let mut names = Vec::new();
    for project in projects {
        let (owner, repo) = owner_and_repo(project);
        let mut shared = false;
        for other in projects {
            if other != project && owner_and_repo(other).1 == repo {
                shared = true;
            }
        }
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
