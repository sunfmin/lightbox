//! How what waits in a project is dealt into cards (ADR 0017): one per flow,
//! then one per screen in no flow, each state on exactly one; which state
//! stands for a card; and a state's name in words where no step names it.

use crate::Flow;
use crate::view::Pending;

/// Where a screen state lies among a project's cards.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Home {
    /// On the card of flow `flow`, the first in the file with a step of
    /// it, as its step `step`, the first of them.
    Step { flow: usize, step: usize },
    /// On the card of flow `flow`, the first in the file with a step on
    /// its screen, folded under its step `step`, the first such: a state
    /// off the flow's main line.
    Under { flow: usize, step: usize },
    /// On its screen's own card: no flow has a step on its screen.
    Screen,
}

/// Where the screen state `screen`, `state` lies among `flows`, in the
/// flow file's order: on the first flow that has it as a step; else under
/// the first step on its screen; else on its screen's own card.
pub fn home(flows: &[Flow], screen: &str, state: &str) -> Home {
    let mut under: Option<Home> = None;
    for (at, flow) in flows.iter().enumerate() {
        for (place, step) in flow.steps.iter().enumerate() {
            if step.screen != screen {
                continue;
            }
            if step.state == state {
                return Home::Step {
                    flow: at,
                    step: place,
                };
            }
            if under.is_none() {
                under = Some(Home::Under {
                    flow: at,
                    step: place,
                });
            }
        }
    }
    under.unwrap_or(Home::Screen)
}

/// What a picture at `path` is called, `shows` its screen and state: the
/// first of `flows` with a step of it, and that step; else its screen and
/// state in words; its file's name when no manifest named it.
pub fn title(flows: &[Flow], shows: Option<(&str, &str)>, path: &str) -> String {
    let Some((screen, state)) = shows else {
        return file(path).to_owned();
    };
    if let Home::Step { flow, step } = home(flows, screen, state)
        && let Some(flow) = flows.get(flow)
        && let Some(step) = flow.steps.get(step)
    {
        return within(&flow.name, &step.name);
    }
    within(&words(screen), &words(state))
}

/// What a picture is called by `whole`, its flow or screen, and `part`, its
/// step or state there.
pub fn within(whole: &str, part: &str) -> String {
    format!("{whole}, {part}")
}

/// The file's name at the end of `path`.
pub fn file(path: &str) -> &str {
    match path.rsplit_once('/') {
        Some((_, file)) => file,
        None => path,
    }
}

/// What a card weighs of one of its states (a step, or a picture no
/// manifest named) to pick its cover: why it waits, none when it does
/// not; whether a version of its pictures was passed; whether it has a
/// picture at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Weighed {
    pub waits: Option<Pending>,
    pub passed: bool,
    pub pictured: bool,
}

/// The state that stands for a card, by its place among `states`, in order:
/// the first changed against a version the person passed, or new beside
/// states passed; with none, the first with a picture; with none, the
/// first.
pub fn cover(states: &[Weighed]) -> usize {
    let mut passed = false;
    for state in states {
        passed |= state.passed;
    }
    let mut pictured: Option<usize> = None;
    for (at, state) in states.iter().enumerate() {
        match state.waits {
            Some(Pending::Changed) => return at,
            Some(Pending::New) if passed => return at,
            _ => {}
        }
        if pictured.is_none() && state.pictured {
            pictured = Some(at);
        }
    }
    pictured.unwrap_or(0)
}

/// A state's slug in words, as a page names a state no step names: its
/// `-`, `_` and `.` spaces, a capital that begins a word inside it a
/// space and lower case, its first letter upper case. "no-query",
/// "noQuery" and "no_query" are each "No query".
pub fn words(slug: &str) -> String {
    let mut words = String::with_capacity(slug.len());
    let mut lower = false;
    for character in slug.chars() {
        if matches!(character, '-' | '_' | '.' | ' ') {
            if !words.is_empty() && !words.ends_with(' ') {
                words.push(' ');
            }
            lower = false;
            continue;
        }
        if character.is_uppercase() && lower {
            words.push(' ');
            words.extend(character.to_lowercase());
        } else if words.is_empty() {
            words.extend(character.to_uppercase());
        } else {
            words.push(character);
        }
        lower = character.is_lowercase() || character.is_ascii_digit();
    }
    let kept = words.trim_end().len();
    words.truncate(kept);
    words
}
