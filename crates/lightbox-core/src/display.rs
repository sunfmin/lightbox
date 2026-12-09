//! The width and the appearance the person looks at the pictures in (ADR
//! 0025): one of each, for every project. A picture's own are its variant's
//! dimensions `width` and `appearance`; one that names neither value of a
//! dimension is in whichever is chosen. And the theme (ADR 0030) and the
//! language (ADR 0031) of the desk itself, which choose no picture.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// How wide a window a picture was rendered in: its dimension `width`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Width {
    #[default]
    Wide,
    Narrow,
}

impl Width {
    /// Each, in the order the desk's switch has them.
    pub const ALL: [Width; 2] = [Width::Wide, Width::Narrow];

    /// Its name, the dimension's value.
    pub fn name(self) -> &'static str {
        match self {
            Width::Wide => "wide",
            Width::Narrow => "narrow",
        }
    }

    /// The one `name` names; none for another value.
    pub fn named(name: &str) -> Option<Width> {
        Width::ALL.into_iter().find(|one| one.name() == name)
    }
}

/// Whether a picture was rendered light or dark: its dimension
/// `appearance`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Appearance {
    #[default]
    Light,
    Dark,
}

impl Appearance {
    /// Each, in the order the desk's switch has them.
    pub const ALL: [Appearance; 2] = [Appearance::Light, Appearance::Dark];

    /// Its name, the dimension's value.
    pub fn name(self) -> &'static str {
        match self {
            Appearance::Light => "light",
            Appearance::Dark => "dark",
        }
    }

    /// The one `name` names; none for another value.
    pub fn named(name: &str) -> Option<Appearance> {
        Appearance::ALL.into_iter().find(|one| one.name() == name)
    }
}

/// Whether the desk itself is light or dark, whatever its pictures are (ADR
/// 0030): as the system is until the person chooses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    /// Each, the one before any choice first.
    pub const ALL: [Theme; 3] = [Theme::System, Theme::Light, Theme::Dark];

    /// Its name, as the store and the page have it.
    pub fn name(self) -> &'static str {
        match self {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }

    /// The one `name` names; none for another value.
    pub fn named(name: &str) -> Option<Theme> {
        Theme::ALL.into_iter().find(|one| one.name() == name)
    }
}

/// The language of the desk's own words, whatever its pictures are in (ADR
/// 0031).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Language {
    #[default]
    En,
    Zh,
}

impl Language {
    /// Each, the one before any choice first.
    pub const ALL: [Language; 2] = [Language::En, Language::Zh];

    /// Its name, as the store and the command write it.
    pub fn name(self) -> &'static str {
        match self {
            Language::En => "en",
            Language::Zh => "zh",
        }
    }

    /// The one `name` names; none for another value.
    pub fn named(name: &str) -> Option<Language> {
        Language::ALL.into_iter().find(|one| one.name() == name)
    }

    /// The one the desk's button turns to.
    pub fn other(self) -> Language {
        match self {
            Language::En => Language::Zh,
            Language::Zh => Language::En,
        }
    }

    /// What it calls itself, whatever language the desk is in.
    pub fn itself(self) -> &'static str {
        match self {
            Language::En => "English",
            Language::Zh => "中文",
        }
    }

    /// Its tag, as the page is marked: a browser picks its glyphs, and how
    /// it writes a time, by it.
    pub fn tag(self) -> &'static str {
        match self {
            Language::En => "en",
            Language::Zh => "zh-Hans",
        }
    }
}

/// The width and the appearance chosen, wide and light until one is, and the
/// desk's own theme and language: `display`'s answer, and what the desk shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Display {
    pub width: Width,
    pub appearance: Appearance,
    pub theme: Theme,
    pub language: Language,
}

/// What a picture is in that is not chosen, none of either for a picture in
/// what is. The nearer to what is chosen, the less: nothing, then another
/// appearance, then another width, then both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Astray {
    pub width: Option<Width>,
    pub appearance: Option<Appearance>,
}

impl Astray {
    /// It in words, as a state drawn only there is marked: "dark",
    /// "narrow, dark"; none for nothing.
    pub fn said(self) -> Option<String> {
        let width = self.width.map(Width::name);
        let names: Vec<&str> = (width.into_iter())
            .chain(self.appearance.map(Appearance::name))
            .collect();
        (!names.is_empty()).then(|| names.join(", "))
    }
}

/// The width and the appearance `variant` names, none where it names
/// another value or no such dimension.
fn own(variant: &BTreeMap<String, String>) -> (Option<Width>, Option<Appearance>) {
    (
        variant.get("width").and_then(|name| Width::named(name)),
        variant
            .get("appearance")
            .and_then(|name| Appearance::named(name)),
    )
}

impl Display {
    /// What a picture rendered in `variant` is in that is not chosen.
    pub fn astray(self, variant: &BTreeMap<String, String>) -> Astray {
        let (width, appearance) = own(variant);
        Astray {
            width: width.filter(|own| *own != self.width),
            appearance: appearance.filter(|own| *own != self.appearance),
        }
    }

    /// Of `pictures`, each with the screen state it shows (none when no
    /// manifest named it) and its variant, whether each is shown: of a
    /// state those in what is chosen; with none there, those nearest to
    /// it, so a state never goes missing.
    pub fn shows<S: Ord>(self, pictures: &[(Option<S>, &BTreeMap<String, String>)]) -> Vec<bool> {
        let mut nearest: BTreeMap<&S, Astray> = BTreeMap::new();
        for (state, variant) in pictures {
            if let Some(state) = state {
                let astray = self.astray(variant);
                let least = nearest
                    .get(state)
                    .map_or(astray, |least| astray.min(*least));
                nearest.insert(state, least);
            }
        }
        let mut shows = Vec::new();
        for (state, variant) in pictures {
            let least = state.as_ref().and_then(|state| nearest.get(state));
            shows.push(least.is_none_or(|least| self.astray(variant) == *least));
        }
        shows
    }
}

/// The values that tell `variant` from the others shown beside it, in its
/// dimensions' order: each but a width and an appearance there is to
/// choose.
pub fn beyond(variant: &BTreeMap<String, String>) -> Vec<&str> {
    let (width, appearance) = own(variant);
    let mut values = Vec::new();
    for (dimension, value) in variant {
        let chosen = match dimension.as_str() {
            "width" => width.is_some(),
            "appearance" => appearance.is_some(),
            _ => false,
        };
        if !chosen {
            values.push(value.as_str());
        }
    }
    values
}
