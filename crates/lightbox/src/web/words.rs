//! The desk's own words in the language chosen (ADR 0029). The page's code,
//! Rust and scripts alike, writes them in English; web/zh.json has each in
//! Chinese by its English, `{name}` in both where something is put in. What
//! has no entry is said in English.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use lightbox_core::face::Language;

/// The Chinese of each of the desk's words.
const CHINESE: &str = include_str!("zh.json");

static ZH: LazyLock<BTreeMap<String, String>> =
    LazyLock::new(|| serde_json::from_str(CHINESE).unwrap_or_default());

/// The words for the page's scripts, which say theirs by them (page.js,
/// `say`); nothing in English.
pub fn script(language: Language) -> String {
    match language {
        Language::En => String::new(),
        Language::Zh => format!("<script type=application/json id=words>{CHINESE}</script>"),
    }
}

/// `text` in `language`.
pub fn say(language: Language, text: &str) -> &str {
    match language {
        Language::En => text,
        Language::Zh => ZH.get(text).map_or(text, String::as_str),
    }
}

/// `text` in `language`, each `{name}` in it what `holds` has by that name,
/// as it is: HTML stays HTML.
pub fn fill(language: Language, text: &str, holds: &[(&str, &str)]) -> String {
    let mut filled = String::new();
    let mut rest = say(language, text);
    while let Some((before, (name, after))) = rest
        .split_once('{')
        .and_then(|(before, rest)| Some((before, rest.split_once('}')?)))
    {
        filled.push_str(before);
        let held = holds.iter().find(|(one, _)| *one == name);
        filled.push_str(held.map_or("", |(_, held)| held));
        rest = after;
    }
    filled.push_str(rest);
    filled
}

/// `count` of `one`, its English plural an added s: "1 flow", "3 flows".
pub fn plural(language: Language, count: usize, one: &str) -> String {
    match (language, count) {
        (Language::En, 1) => format!("1 {one}"),
        (Language::En, _) => format!("{count} {one}s"),
        (Language::Zh, _) => fill(
            language,
            &format!("{{count}} {one}"),
            &[("count", &count.to_string())],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lightbox_core::alignment::{Group, SAID};
    use lightbox_core::card::words;
    use lightbox_core::desk::{DIRECTORY, ROOT, SCREEN};
    use lightbox_core::difference::{Area, Difference};
    use lightbox_core::display::{Appearance, Width};
    use lightbox_core::face::Theme;

    /// The code that says the desk's words.
    const CODE: [&str; 5] = [
        include_str!("../web.rs"),
        include_str!("desk.rs"),
        include_str!("receipt.rs"),
        include_str!("page.js"),
        include_str!("desk.js"),
    ];

    /// The string each call of `call` in `code` is given first, after the
    /// language; a call given none there says what is checked by itself.
    fn given(code: &str, call: &str) -> Vec<String> {
        let mut given = Vec::new();
        for (at, _) in code.match_indices(call) {
            // Another function, whose name ends as this one's.
            if code[..at].ends_with(|before: char| before.is_alphanumeric() || before == '_') {
                continue;
            }
            let rest = &code[at + call.len()..];
            let Some((before, text)) = rest.split_once('"') else {
                continue;
            };
            let only =
                |one: char| one.is_alphanumeric() || one.is_whitespace() || "_.,".contains(one);
            if before.chars().all(only) {
                given.extend(text.split_once('"').map(|(text, _)| text.to_owned()));
            }
        }
        given
    }

    fn holes(text: &str) -> Vec<&str> {
        let mut holes: Vec<&str> = (text.split('{').skip(1))
            .filter_map(|rest| Some(rest.split_once('}')?.0))
            .collect();
        holes.sort_unstable();
        holes
    }

    #[test]
    fn every_word_the_desk_says_has_its_chinese_and_none_is_left_over() {
        let zh: BTreeMap<String, String> = serde_json::from_str(CHINESE).expect("zh.json parses");
        let mut said = Vec::new();
        for code in CODE {
            for call in ["say(", "saying(", "fill("] {
                said.extend(given(code, call));
            }
            for call in ["plural(", "counted("] {
                said.extend(
                    given(code, call)
                        .iter()
                        .map(|one| format!("{{count}} {one}")),
                );
            }
        }
        assert!(said.len() > 100, "the calls are found: {said:?}");
        said.extend(SAID.map(|(_, words)| words.to_owned()));
        said.extend(Group::ALL.map(|group| group.said().1.to_owned()));
        // What the store's words, a badge's or a switch's, are called.
        said.extend(Theme::ALL.map(|one| words(one.name())));
        let shown =
            (Width::ALL.map(Width::name).into_iter()).chain(Appearance::ALL.map(Appearance::name));
        for word in shown {
            // On its button, and in "Only in dark".
            said.extend([words(word), word.to_owned()]);
        }
        for word in ["undelivered", "pass", "needs_change", "accept", "ignore"] {
            said.push(words(word));
        }
        for word in ["unread", "read", "done"] {
            said.push(words(word));
        }
        // What the view says in English, which desk.js says by the catalogue.
        let area = Area {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        };
        for pixels in [0, 28] {
            let share = Difference::Seen { pixels, area }.said((100, 10));
            said.push(share.replace("2.8%", "{share}").replace("0.1%", "{share}"));
        }
        said.extend([ROOT, SCREEN, DIRECTORY].map(str::to_owned));
        said.push(Difference::Resized.said((1, 1)));
        said.push(Difference::Unseen.said((1, 1)));
        for went in [
            "The flow is deleted",
            "Only these steps are deleted: the flow stays",
        ] {
            let core = include_str!("../../../lightbox-core/src/desk.rs");
            assert!(core.contains(went), "the view says {went:?}");
            said.push(went.to_owned());
        }
        let missing: Vec<_> = said.iter().filter(|one| !zh.contains_key(*one)).collect();
        assert!(missing.is_empty(), "zh.json lacks {missing:#?}");
        for (english, chinese) in &zh {
            assert_eq!(holes(english), holes(chinese), "{english}");
            assert!(said.contains(english), "nothing says {english:?}");
        }
    }

    #[test]
    fn what_is_put_in_is_put_in_as_it_is() {
        let holds = [("count", "{name}"), ("name", "x")];
        assert_eq!(
            fill(Language::En, "{count} of {name}", &holds),
            "{name} of x"
        );
        assert_eq!(plural(Language::En, 1, "flow"), "1 flow");
        assert_eq!(plural(Language::En, 2, "flow"), "2 flows");
        assert_eq!(plural(Language::Zh, 2, "flow"), "2 个流程");
    }
}
