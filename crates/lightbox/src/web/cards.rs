//! A project's inbox page's cards (docs/design.md, Layout): closed, one
//! picture beside what the card gathers and how much of it waits; opened
//! in place, the flow's strip, a screen's states, or a folder's pictures.

use std::fmt::Write;

use lightbox_core::Change;
use lightbox_core::card::words;
use lightbox_core::view::{Card, Gathers, Picture, Shown, Tally, Version};

use super::{Place, card, escape, places, plural, said, source, strip};

/// Every card, in the page's order, in a grid as wide as the window.
pub(super) fn all(out: &mut String, cards: &[Card]) {
    out.push_str("<div class=cards>");
    for card in cards {
        one(out, card);
    }
    out.push_str("</div>");
}

/// What a closed card says of itself: its kind and name, which key it is
/// kept open by, its description, how many it holds, and its cover: the
/// picture, and why it is the one shown.
struct Face<'a> {
    kind: &'static str,
    name: &'a str,
    description: &'a str,
    holds: String,
    picture: Option<&'a Version>,
    why: String,
}

/// One card: closed, its face; opened, what it gathers.
fn one(out: &mut String, gathered: &Card) {
    let face = face(gathered);
    let tally = tally(&gathered.tally);
    let _ = write!(
        out,
        "<details class=card data-key=\"{kind}:{key}\"><summary>\
         <span class=cover>{picture}</span>\
         <span class=head><b class=name>{name}</b> <span class=holds>{holds}, {tally}</span><span class=slot></span></span>\
         <span class=line>{description}</span><span class=\"line why\">{why}</span></summary>",
        kind = face.kind,
        key = escape(face.name),
        picture = face.picture.map_or_else(
            || String::from("<span class=gap>No picture yet</span>"),
            |version| format!("<img loading=lazy {} alt=\"\">", source(version)),
        ),
        name = escape(face.name),
        holds = face.holds,
        description = escape(face.description),
        why = face.why,
    );
    match &gathered.gathers {
        Gathers::Flow { flow } => strip(out, flow, None),
        Gathers::Screen { screen } => {
            let pictures: Vec<Picture> = (screen.states.iter())
                .map(|state| Picture::Rendered {
                    rendered: state.clone(),
                })
                .collect();
            let states: Vec<Place<'_>> = (screen.states.iter().zip(&pictures))
                .map(|(state, picture)| Place {
                    number: None,
                    name: words(&state.state),
                    description: "",
                    picture,
                    others: &[],
                })
                .collect();
            places(out, &states, &[], None);
        }
        Gathers::Directory { directory } => {
            out.push_str("<div class=grid>");
            for shown in &directory.images {
                card(out, shown, None, "");
            }
            out.push_str("</div>");
        }
    }
    out.push_str("</details>");
}

/// `card`'s face, its cover the picture it names.
fn face(card: &Card) -> Face<'_> {
    match &card.gathers {
        Gathers::Flow { flow } => {
            let step = flow.steps.get(card.cover);
            let picture = step.and_then(|step| match &step.picture {
                Picture::Rendered { rendered } => (rendered.variants.get(rendered.representative))
                    .map(|variant| (&variant.shown.compared.version, rendered.outcome)),
                Picture::Latest { latest } => {
                    Some((&latest.variant.shown.compared.version, Change::Unchanged))
                }
                Picture::Gap => None,
            });
            let why = step.map_or_else(String::new, |step| {
                let outcome = picture.map_or(Change::Unchanged, |(_, outcome)| outcome);
                why(
                    &format!("Step {}", card.cover + 1),
                    outcome,
                    &step.step.name,
                )
            });
            Face {
                kind: "flow",
                name: &flow.name,
                description: &flow.description,
                holds: plural(flow.steps.len(), "step"),
                picture: picture.map(|(version, _)| version),
                why,
            }
        }
        Gathers::Screen { screen } => {
            let state = screen.states.get(card.cover);
            let picture = state.and_then(|state| state.variants.get(state.representative));
            Face {
                kind: "screen",
                name: &screen.screen,
                description: "A screen in no flow",
                holds: plural(screen.states.len(), "state"),
                picture: picture.map(|variant| &variant.shown.compared.version),
                why: state.map_or_else(String::new, |state| {
                    why(&words(&state.state), state.outcome, "")
                }),
            }
        }
        Gathers::Directory { directory } => {
            let image: Option<&Shown> = directory.images.get(card.cover);
            let name = match directory.directory.as_str() {
                "" => "(the repo's root)",
                name => name,
            };
            Face {
                kind: "directory",
                name,
                description: "Pictures no manifest named",
                holds: plural(directory.images.len(), "picture"),
                picture: image.map(|shown| &shown.compared.version),
                why: image.map_or_else(String::new, |shown| {
                    let file = shown.path.rsplit('/').next().unwrap_or(&shown.path);
                    why(file, shown.outcome, "")
                }),
            }
        }
    }
}

/// Why the cover is the one shown: `what` and its `outcome`, "Step 3
/// changed", in the outcome's hue, then `name`.
fn why(what: &str, outcome: Change, name: &str) -> String {
    let name = if name.is_empty() {
        String::new()
    } else {
        format!(" {}", escape(name))
    };
    match outcome {
        Change::Unchanged => format!("<b>{}</b>{name}", escape(what)),
        outcome => format!(
            "<span class=\"badge {word}\">{what} {word}</span>{name}",
            word = outcome.as_str(),
            what = escape(what),
        ),
    }
}

/// How many of a card's states wait, in words: "2 changed".
fn tally(tally: &Tally) -> String {
    said(
        &[(tally.new, "new"), (tally.changed, "changed")],
        "none waiting",
    )
}
