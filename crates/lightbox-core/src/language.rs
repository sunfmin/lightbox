//! The languages the person reads the desk in (ADR 0012): which pictures
//! are in one of them, and which fold away. A picture's language is its
//! variant's dimension [`DIMENSION`], a tag such as `zh-Hans`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The dimension of a manifest's variants that names a picture's language.
pub const DIMENSION: &str = "language";

/// `languages`' answer, and what each page that shows pictures by
/// language offers the person to choose from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Languages {
    /// Those the person chose, in their order; none for every language.
    pub chosen: Vec<String>,
    /// Those to choose from: the chosen, then each other a picture was
    /// rendered in and each one's language alone (`zh` of `zh-Hans`).
    pub offered: Vec<String>,
}

impl Languages {
    /// `chosen`, and what is offered beside it when pictures were
    /// rendered in `rendered`.
    pub fn new(chosen: Vec<String>, rendered: &[String]) -> Languages {
        let mut others = std::collections::BTreeSet::new();
        for language in rendered {
            others.insert(language.as_str());
            if let Some((alone, _)) = language.split_once('-') {
                others.insert(alone);
            }
        }
        let mut offered = chosen.clone();
        for other in others {
            if !offered.iter().any(|one| one.eq_ignore_ascii_case(other)) {
                offered.push(other.to_owned());
            }
        }
        Languages { chosen, offered }
    }

    /// Whether there is nothing to choose: no picture names a language.
    pub fn is_empty(&self) -> bool {
        self.offered.is_empty()
    }
}

/// Whether `language` is written as a language tag: letters and digits, `-`
/// between its parts.
pub fn is_tag(language: &str) -> bool {
    (language.split('-'))
        .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_alphanumeric()))
}

/// The language agents write in for the person (ADR 0032): the first they
/// chose, English with none.
pub fn wanted(chosen: &[String]) -> &str {
    chosen.first().map_or("en", String::as_str)
}

/// `languages` as the store keeps a choice: each once, the first first;
/// the first that is no language tag when one is not.
pub fn choice(languages: Vec<String>) -> Result<Vec<String>, String> {
    let mut chosen: Vec<String> = Vec::new();
    for language in languages {
        if !is_tag(&language) {
            return Err(language);
        }
        if !chosen.iter().any(|one| one.eq_ignore_ascii_case(&language)) {
            chosen.push(language);
        }
    }
    Ok(chosen)
}

/// Whether a picture rendered in `variant` is in `language`.
pub fn speaks(variant: &BTreeMap<String, String>, language: &str) -> bool {
    (variant.get(DIMENSION)).is_some_and(|own| within(own, language))
}

/// Whether the tag `own` is of `language`: that tag, or a narrower one, as
/// `zh-Hans` is of `zh`.
pub fn within(own: &str, language: &str) -> bool {
    let starts = own
        .get(..language.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(language));
    starts && matches!(own.as_bytes().get(language.len()), None | Some(b'-'))
}

/// Whether a picture rendered in `variant` folds away when the person
/// chose `chosen`: it names a language, and none of those. With none
/// chosen nothing folds.
pub fn folds(variant: &BTreeMap<String, String>, chosen: &[String]) -> bool {
    !chosen.is_empty()
        && variant.contains_key(DIMENSION)
        && !chosen.iter().any(|language| speaks(variant, language))
}

/// Of `pictures`, each with the screen state it shows (none when no
/// manifest named it) and its variant, whether each waits for a verdict
/// when the person chose `chosen` (ADR 0012): one in a language chosen,
/// or in none, does; one in another does not, but for the first of a
/// state none of whose pictures waits so, its one picture. With none
/// chosen every one does.
pub fn waiting<S: Ord>(
    pictures: &[(Option<S>, &BTreeMap<String, String>)],
    chosen: &[String],
) -> Vec<bool> {
    // The states with a picture that waits by its language; then each
    // other state as its first picture is met.
    let mut shown = std::collections::BTreeSet::new();
    for (state, variant) in pictures {
        if !folds(variant, chosen) {
            shown.insert(state);
        }
    }
    let mut waits = Vec::new();
    for (state, variant) in pictures {
        let first = state.is_some() && shown.insert(state);
        waits.push(first || !folds(variant, chosen));
    }
    waits
}
