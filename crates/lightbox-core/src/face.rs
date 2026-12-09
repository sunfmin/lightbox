//! How the desk itself looks (ADR 0029): the language its own words are in,
//! and its theme. The pictures on it follow neither: theirs are chosen apart
//! ([`crate::language`], [`crate::display`]).

use serde::{Deserialize, Serialize};

/// The language of the desk's own words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Language {
    #[default]
    En,
    Zh,
}

impl Language {
    /// Each, in the order the desk's switch has them.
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

/// The desk's colours: light, dark, or whichever the system is in.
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
    /// Each, in the order the desk's switch has them.
    pub const ALL: [Theme; 3] = [Theme::System, Theme::Light, Theme::Dark];

    /// Its name, as the store, the command and the page's style write it.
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

/// The language and the theme chosen, English and the system's until one
/// is: `face`'s answer, and how the desk is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Face {
    pub language: Language,
    pub theme: Theme,
}
