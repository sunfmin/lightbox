//! Which names of screens and states look like a variant's (ADR 0032): they
//! hold a word for a language, an appearance, a size or a text size, and the
//! project's pictures differ by that. Such a picture is another variant of a
//! state, not a state of its own.

use std::collections::{BTreeMap, BTreeSet};

use crate::gap::Drawn;
use crate::language::DIMENSION;

/// What a word of a name may say a picture was rendered in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Language,
    Appearance,
    Size,
    Text,
}

const KINDS: [Kind; 4] = [Kind::Language, Kind::Appearance, Kind::Size, Kind::Text];

impl Kind {
    /// The dimensions of a manifest's variants that say it.
    fn dimensions(self) -> &'static [&'static str] {
        match self {
            Kind::Language => &[DIMENSION],
            Kind::Appearance => &["appearance"],
            Kind::Size => &["size", "width", "device", "orientation"],
            Kind::Text => &["text"],
        }
    }
}

/// The languages apps are translated into, by their tags and English names.
const LANGUAGES: &[(&str, &str)] = &[
    ("ar", "arabic"),
    ("bg", "bulgarian"),
    ("bn", "bengali"),
    ("ca", "catalan"),
    ("cs", "czech"),
    ("da", "danish"),
    ("de", "german"),
    ("el", "greek"),
    ("en", "english"),
    ("es", "spanish"),
    ("et", "estonian"),
    ("fa", "persian"),
    ("fi", "finnish"),
    ("fr", "french"),
    ("he", "hebrew"),
    ("hi", "hindi"),
    ("hr", "croatian"),
    ("hu", "hungarian"),
    ("id", "indonesian"),
    ("it", "italian"),
    ("ja", "japanese"),
    ("ko", "korean"),
    ("lt", "lithuanian"),
    ("lv", "latvian"),
    ("ms", "malay"),
    ("nb", "norwegian"),
    ("nl", "dutch"),
    ("no", "norwegian"),
    ("pl", "polish"),
    ("pt", "portuguese"),
    ("ro", "romanian"),
    ("ru", "russian"),
    ("sk", "slovak"),
    ("sl", "slovenian"),
    ("sr", "serbian"),
    ("sv", "swedish"),
    ("th", "thai"),
    ("tr", "turkish"),
    ("uk", "ukrainian"),
    ("ur", "urdu"),
    ("vi", "vietnamese"),
    ("zh", "chinese"),
];

/// The tags that are words of a name too, as in `no-results`: one is a
/// language only among others that are none.
const WORDS: &[&str] = &["he", "hi", "id", "it", "ms", "no", "uk"];

/// What may follow a language in its tag.
const SUBTAGS: &[&str] = &["hans", "hant", "us", "gb", "br", "cn", "tw", "hk", "mx"];

/// One part of a name: a word that may say what a picture was rendered in,
/// in one form, or any other.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Says(Kind, String),
    Plain(String),
}

/// The words of `name`, in lower case: parted at whatever is no letter or
/// digit, and where a capital follows a small letter, but in `iPhone`.
fn words(name: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut small = false;
    for letter in name.chars() {
        let capital = letter.is_uppercase() && small && word != "i";
        if (capital || !letter.is_alphanumeric()) && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        if letter.is_alphanumeric() {
            word.extend(letter.to_lowercase());
        }
        small = letter.is_lowercase();
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

/// Whether `word` is a size in points, such as `375x667`.
fn measures(word: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    (word.split_once('x')).is_some_and(|(width, height)| digits(width) && digits(height))
}

/// Whether `word` is a step of the system's text sizes: `ax3`, `a11y3`, `xxl`.
fn steps(word: &str) -> bool {
    let numbered = |start: &str| {
        let rest = word.strip_prefix(start);
        rest.is_some_and(|rest| rest.bytes().all(|byte| byte.is_ascii_digit()))
    };
    numbered("ax") && word != "ax" || numbered("a11y") || ["xxl", "xxxl"].contains(&word)
}

/// What `word`, before `next`, says of a picture whose widths are `widths`,
/// and whether `next` is part of it.
fn says(word: &str, next: Option<&str>, widths: &BTreeSet<&str>) -> Option<(Kind, String, bool)> {
    if let Some((tag, _)) = LANGUAGES.iter().find(|(tag, _)| *tag == word) {
        let longer = next.filter(|next| SUBTAGS.contains(next));
        let said = match longer {
            Some(subtag) => format!("{tag}-{subtag}"),
            None => (*tag).to_owned(),
        };
        return Some((Kind::Language, said, longer.is_some()));
    }
    if let Some((tag, _)) = LANGUAGES.iter().find(|(_, name)| *name == word) {
        return Some((Kind::Language, (*tag).to_owned(), false));
    }
    let one = |kind| Some((kind, word.to_owned(), false));
    if ["small", "smallest", "large", "larger", "largest", "biggest"].contains(&word) {
        let kind = match next {
            Some("phone" | "screen") => Kind::Size,
            Some("text" | "type" | "font") => Kind::Text,
            _ => return None,
        };
        return Some((kind, word.to_owned(), true));
    }
    match word {
        "dark" | "light" => one(Kind::Appearance),
        "narrow" | "wide" | "landscape" | "portrait" | "iphone" | "ipad" | "tablet" | "desktop" => {
            one(Kind::Size)
        }
        _ if measures(word) || widths.contains(word) => one(Kind::Size),
        _ if steps(word) => one(Kind::Text),
        _ => None,
    }
}

/// `name`, of pictures whose widths are `widths`, in its parts.
fn parts(name: &str, widths: &BTreeSet<&str>) -> Vec<Part> {
    let mut parts = Vec::new();
    let words = words(name);
    let mut left = words.iter().map(String::as_str).peekable();
    while let Some(word) = left.next() {
        match says(word, left.peek().copied(), widths) {
            Some((kind, said, longer)) => {
                if longer {
                    left.next();
                }
                parts.push(Part::Says(kind, said));
            }
            None => parts.push(Part::Plain(word.to_owned())),
        }
    }
    parts
}

/// A language's tag without what narrows it: `zh` of `zh-hans`.
fn alone(tag: &str) -> &str {
    tag.split_once('-').map_or(tag, |(alone, _)| alone)
}

/// A name to judge: its parts, and its stem, which holds its screen.
struct Named<'a> {
    name: &'a str,
    parts: Vec<Part>,
    stem: Stem,
}

impl Named<'_> {
    /// `name`, in `screen`, none for a screen's own, of pictures whose widths
    /// are `widths`.
    fn new<'a>(screen: Option<&str>, name: &'a str, widths: &BTreeSet<&str>) -> Named<'a> {
        let parts = parts(name, widths);
        let blanked = parts.iter().map(|part| match part {
            Part::Says(..) => None,
            Part::Plain(word) => Some(word.clone()),
        });
        let stem = (screen.map(str::to_owned), blanked.collect());
        Named { name, parts, stem }
    }
}

/// What a name says a picture was rendered in, each with its kind.
fn said(parts: &[Part]) -> impl Iterator<Item = (Kind, &str)> {
    parts.iter().filter_map(|part| match part {
        Part::Says(kind, said) => Some((*kind, said.as_str())),
        Part::Plain(_) => None,
    })
}

/// A name in its screen, none for a screen's own, each word that says a variant left blank: what two
/// names share that differ by their variant alone.
type Stem = (Option<String>, Vec<Option<String>>);

/// Of `names`, the stems whose names differ by what they say: they say two
/// things, or one, and the stem without it is a name too. A tag that is a
/// word as well counts for nothing here.
fn differing(names: &[Named<'_>]) -> BTreeSet<Stem> {
    let mut stems: BTreeMap<&Stem, BTreeSet<&Vec<Part>>> = BTreeMap::new();
    let mut plain = BTreeSet::new();
    for named in names {
        if said(&named.parts).next().is_none() {
            plain.insert(&named.stem);
        } else if said(&named.parts).any(|(_, said)| !WORDS.contains(&said)) {
            stems.entry(&named.stem).or_default().insert(&named.parts);
        }
    }
    let mut differing = BTreeSet::new();
    for (stem, alike) in stems {
        let (screen, words) = stem;
        let mut without = words.clone();
        without.retain(Option::is_some);
        if alike.len() > 1 || plain.contains(&(screen.clone(), without)) {
            differing.insert((screen.clone(), words.clone()));
        }
    }
    differing
}

/// The names in `pictures` that look like a variant's: a screen, with no
/// state, or a screen's state.
pub fn lookalikes(pictures: &[Drawn]) -> BTreeSet<(String, Option<String>)> {
    let mut widths: BTreeMap<(&str, &str), BTreeSet<&str>> = BTreeMap::new();
    let mut rendered: BTreeMap<Kind, BTreeSet<&str>> = BTreeMap::new();
    for picture in pictures {
        let Some((screen, state)) = &picture.shows else {
            continue;
        };
        let size = picture.variant.get("size");
        let width = size.and_then(|size| size.split_once('x')).map(|(w, _)| w);
        (widths.entry((screen, state)).or_default()).extend(width);
        for kind in KINDS {
            let values = kind.dimensions().iter();
            let values = values.filter_map(|name| picture.variant.get(*name));
            let values = values.map(String::as_str);
            rendered.entry(kind).or_default().extend(values);
        }
    }
    let screens: BTreeSet<&str> = widths.keys().map(|(screen, _)| *screen).collect();
    let mut names: Vec<Named<'_>> = Vec::new();
    names.extend((screens.iter()).map(|screen| Named::new(None, screen, &BTreeSet::new())));
    for ((screen, state), widths) in &widths {
        names.push(Named::new(Some(screen), state, widths));
    }
    let differing = differing(&names);
    // What the project's pictures differ by, as their variants say and as
    // their names do: the kinds, and of the languages which.
    let mut kinds: BTreeSet<Kind> = BTreeSet::new();
    let mut languages: BTreeSet<String> = BTreeSet::new();
    for (kind, values) in rendered {
        if values.len() > 1 {
            kinds.insert(kind);
        }
        if kind == Kind::Language {
            languages.extend((values.iter()).map(|tag| alone(&tag.to_lowercase()).to_owned()));
        }
    }
    for named in &names {
        if differing.contains(&named.stem) {
            for (kind, said) in said(&named.parts) {
                kinds.insert(kind);
                if kind == Kind::Language {
                    languages.insert(alone(said).to_owned());
                }
            }
        }
    }
    let varies = |(kind, said): (Kind, &str)| match kind {
        Kind::Language => !WORDS.contains(&said) && languages.contains(alone(said)),
        _ => kinds.contains(&kind),
    };
    let mut found = BTreeSet::new();
    for named in &names {
        let says = said(&named.parts).next().is_some();
        if says && (differing.contains(&named.stem) || said(&named.parts).any(varies)) {
            let name = named.name.to_owned();
            found.insert(match &named.stem.0 {
                Some(screen) => (screen.clone(), Some(name)),
                None => (name, None),
            });
        }
    }
    found
}
