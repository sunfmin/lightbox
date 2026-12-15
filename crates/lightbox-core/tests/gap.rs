//! What is missing of a project (ADR 0032), at `gap`'s public functions:
//! each gap, each excuse, and the language the labels are wanted in.

use std::collections::BTreeMap;

use agent_cli_runtime::File;
use lightbox_core::gap::{Asked, Drawn, Gap, Kind, gaps, next, once_landed};
use lightbox_core::{Batch, Declared, Excuse, Excuses, Flow, Image, Step};

/// A picture of `screen` in `state`, rendered in `variant`.
fn shot(screen: &str, state: &str, variant: &[(&str, &str)]) -> Drawn {
    let pairs = variant.iter();
    let variant: BTreeMap<String, String> = pairs
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    Drawn {
        path: format!("out/{screen}-{state}-{}.png", variant.len()),
        shows: Some((screen.to_owned(), state.to_owned())),
        variant,
    }
}

/// A repo whose labels are in English and whose one flow walks `steps`.
fn walks(steps: &[(&str, &str)]) -> Declared {
    let steps = steps.iter().map(|(screen, state)| Step {
        name: String::from("Go on"),
        description: String::from("What is next"),
        screen: (*screen).to_owned(),
        state: (*state).to_owned(),
    });
    Declared {
        flows: Some(vec![Flow {
            name: String::from("Book a table"),
            description: String::from("A guest has a table"),
            steps: steps.collect(),
        }]),
        language: Some(String::from("en")),
        excuses: Excuses::default(),
    }
}

fn excuse(screen: &str, state: Option<&str>, reason: &str) -> Excuse {
    Excuse {
        screen: screen.to_owned(),
        state: state.map(str::to_owned),
        reason: reason.to_owned(),
    }
}

/// Each gap's kind, and what it is of as `<screen>/<state>`, else the screen.
fn told(gaps: &[Gap]) -> Vec<(Kind, Vec<String>)> {
    let names = |gap: &Gap| {
        let mut names = Vec::new();
        for (screen, states) in &gap.of {
            names.extend(states.iter().map(|state| format!("{screen}/{state}")));
            if states.is_empty() {
                names.push(screen.clone());
            }
        }
        names
    };
    gaps.iter().map(|gap| (gap.kind, names(gap))).collect()
}

/// The names of `pictures` that look like a variant's, their flows aside.
fn variants(pictures: &[Drawn], excuses: Excuses) -> Vec<String> {
    let declared = Declared {
        excuses,
        ..Declared::default()
    };
    let all = told(&gaps(pictures, &declared, &[]));
    let mut of = all
        .into_iter()
        .filter(|(kind, _)| *kind == Kind::VariantInName);
    of.next().map(|(_, names)| names).unwrap_or_default()
}

#[test]
fn a_project_whose_steps_are_drawn_and_screens_placed_has_no_gap_and_no_task() {
    let pictures = [
        shot("search", "results", &[]),
        shot("search", "empty", &[]),
        shot("book", "chosen", &[]),
    ];
    let declared = walks(&[("search", "results"), ("book", "chosen")]);
    assert_eq!(gaps(&pictures, &declared, &[]), []);
    let asked = Asked {
        project: String::from("example.test/t"),
        declared,
        all: true,
    };
    assert_eq!(next(&asked, &pictures, &[]).tasks, []);
    // A repo that draws nothing and declares nothing is asked for nothing.
    assert_eq!(gaps(&[], &Declared::default(), &[]), []);
}

#[test]
fn a_step_no_picture_shows_and_a_screen_in_no_flow_are_gaps() {
    let pictures = [
        shot("search", "results", &[]),
        shot("paywall", "offered", &[]),
    ];
    let declared = walks(&[("search", "results"), ("search", "map"), ("book", "chosen")]);
    let found = told(&gaps(&pictures, &declared, &[]));
    let expected = [
        (Kind::ScreenInNoFlow, vec!["paywall/offered".to_owned()]),
        (
            Kind::StepWithoutPicture,
            vec!["book/chosen".to_owned(), "search/map".to_owned()],
        ),
    ];
    assert_eq!(found, expected);
}

#[test]
fn pictures_with_no_flow_file_are_one_gap_and_those_no_manifest_names_another() {
    let mut loose = shot("a", "b", &[]);
    loose.shows = None;
    loose.path = String::from("shots/home.png");
    let found = told(&gaps(
        &[loose, shot("a", "b", &[])],
        &Declared::default(),
        &[],
    ));
    let expected = [
        (Kind::UnnamedPictures, vec!["shots/home.png".to_owned()]),
        (Kind::NoFlowFile, vec![]),
    ];
    assert_eq!(found, expected);
}

#[test]
fn a_batch_replaces_what_it_draws_and_its_directories_and_leaves_the_rest() {
    let at = |path: &str| Drawn::new(path, None);
    let image = |path: &str| Image {
        path: path.to_owned(),
        file: File {
            part: String::from("image"),
            name: path.to_owned(),
            content_type: String::from("image/png"),
            bytes: Vec::new(),
        },
        shot: None,
    };
    let batch = Batch {
        worktree: String::from("/w"),
        origin: String::from("https://example.test/t.git"),
        branch: None,
        commit: None,
        ancestors: Vec::new(),
        told: Vec::new(),
        misplaced: Vec::new(),
        dirty: false,
        directories: vec![String::from("shots")],
        submitter: String::from("t"),
        images: vec![image("shots/new.png"), image("web/again.png")],
        declared: Declared::default(),
    };
    let mut landed = vec![at("shots/old.png"), at("web/again.png")];
    landed.push(Drawn {
        path: String::from("web/home.png"),
        ..shot("home", "open", &[("appearance", "dark")])
    });
    let kept = landed[2].clone();
    assert_eq!(
        once_landed(landed, &batch),
        [kept, at("shots/new.png"), at("web/again.png")]
    );
}

#[test]
fn a_name_that_differs_from_another_by_a_variant_s_word_looks_like_one() {
    let light = &[("appearance", "light"), ("size", "402x874")][..];
    let small = &[("appearance", "light"), ("size", "320x850")][..];
    let pictures = [
        // Languages named as states, though no picture's variants say one.
        shot("mate", "de", light),
        shot("mate", "zh-Hans", light),
        shot("mate", "it", light),
        shot("mate", "opened", light),
        // One by its English name, known from the others.
        shot("game", "in-german", light),
        shot("game", "playing", light),
        shot("game", "playing-dark", light),
        shot("about", "largeText", light),
        shot("about", "a11y3", light),
        shot("about", "small-phone", light),
        // A number is a size only where it is the picture's own width.
        shot("board", "320", small),
        shot("board", "on-375x667", light),
        shot("people", "150", light),
        shot("ipad", "home-landscape", light),
        // Words that are tags too, and others that hold one.
        shot("search", "no-results", light),
        shot("search", "name-it", light),
        shot("search", "highlighted", light),
    ];
    assert_eq!(
        variants(&pictures, Excuses::default()),
        [
            "about/a11y3",
            "about/largeText",
            "about/small-phone",
            "board/320",
            "board/on-375x667",
            "game/in-german",
            "game/playing-dark",
            "ipad",
            "mate/de",
            "mate/it",
            "mate/zh-Hans",
        ]
    );
}

#[test]
fn a_word_the_pictures_do_not_differ_by_is_a_name_like_any_other() {
    let pictures = [
        shot("lamp", "light", &[]),
        shot("menu", "french", &[]),
        // A language no picture is rendered in, whichever others are.
        shot("radio", "german-songs", &[]),
        shot("call", "no-answer", &[]),
        shot("call", "it-rings", &[]),
    ];
    assert_eq!(variants(&pictures, Excuses::default()), [""; 0]);
    // Rendered in two appearances and in French, the project differs by both.
    let dark = &[("appearance", "dark"), ("language", "fr")][..];
    let mut more = pictures.to_vec();
    more.push(shot("home", "open", &[("appearance", "light")]));
    more.push(shot("home", "open", dark));
    assert_eq!(
        variants(&more, Excuses::default()),
        ["lamp/light", "menu/french"]
    );
}

#[test]
fn an_excuse_with_its_reason_closes_its_gap_and_one_without_or_of_what_is_gone_is_a_gap() {
    let pictures = [
        shot("search", "results", &[("appearance", "light")]),
        shot(
            "search",
            "results",
            &[("appearance", "dark"), ("size", "s")],
        ),
        shot("not-found", "default", &[]),
        shot("lamp", "light", &[]),
        shot("ipad", "sold", &[("size", "m")]),
    ];
    let mut declared = walks(&[("search", "results"), ("lamp", "light"), ("ipad", "sold")]);
    let open = [
        (
            Kind::VariantInName,
            vec!["ipad".to_owned(), "lamp/light".to_owned()],
        ),
        (Kind::ScreenInNoFlow, vec!["not-found/default".to_owned()]),
    ];
    assert_eq!(told(&gaps(&pictures, &declared, &[])), open);
    let why = "what it shows";
    declared.excuses = Excuses {
        no_flow: vec![excuse("not-found", None, "no goal leads there")],
        no_variant: vec![
            excuse("lamp", Some("light"), why),
            excuse("ipad", None, why),
        ],
    };
    assert_eq!(gaps(&pictures, &declared, &[]), []);
    // An excuse of a screen's own name is none of its states'.
    declared.excuses.no_variant = vec![excuse("lamp", None, why), excuse("ipad", None, why)];
    let lamp = [(Kind::VariantInName, vec!["lamp/light".to_owned()])];
    assert_eq!(told(&gaps(&pictures, &declared, &[])), lamp);
    declared.excuses = Excuses {
        no_flow: vec![
            excuse("not-found", None, " "),
            excuse("old-page", None, "an error page"),
        ],
        no_variant: vec![
            excuse("lamp", Some("light"), why),
            excuse("ipad", None, why),
            excuse("lamp", Some("dark"), why),
        ],
    };
    let bad = ["lamp/dark", "not-found", "old-page"].map(str::to_owned);
    assert_eq!(
        told(&gaps(&pictures, &declared, &[])),
        [(Kind::BadExcuse, bad.to_vec())]
    );
    let asked = Asked {
        project: String::from("example.test/t"),
        declared,
        all: true,
    };
    let tasks = next(&asked, &pictures, &[]).tasks;
    let files: Vec<_> = tasks.iter().map(|task| &task.files[..]).collect();
    assert_eq!(files, [["lightbox.excuses.json"]]);
}

#[test]
fn labels_are_wanted_in_the_first_language_chosen_else_in_any_declared() {
    let pictures = [shot("search", "results", &[])];
    let wrong = |language: Option<&str>, chosen: &[&str]| {
        let mut declared = walks(&[("search", "results")]);
        declared.language = language.map(str::to_owned);
        let chosen: Vec<String> = chosen.iter().map(|one| (*one).to_owned()).collect();
        let found = told(&gaps(&pictures, &declared, &chosen));
        assert!(found.iter().all(|(kind, _)| *kind == Kind::LabelLanguage));
        !found.is_empty()
    };
    for (chosen, met, unmet) in [
        (
            &["zh"][..],
            &["zh", "zh-Hans", "zh-Hant"][..],
            &["en", "zhx"][..],
        ),
        (&["zh", "en"], &["zh", "zh-Hans"], &["en"]),
        (&["zh-Hans"], &["zh-Hans"], &["zh", "zh-Hant"]),
        (&[], &["en", "en-US", "zh-Hans"], &[]),
    ] {
        for language in met {
            assert!(!wrong(Some(language), chosen), "{language} of {chosen:?}");
        }
        for language in unmet {
            assert!(wrong(Some(language), chosen), "{language} of {chosen:?}");
        }
        assert!(wrong(None, chosen), "none of {chosen:?}");
    }
}

#[test]
fn each_kind_of_gap_is_one_task_the_first_alone_without_all() {
    let light = &[("appearance", "light")][..];
    let pictures = [
        shot("mate", "de", light),
        shot("mate", "en", light),
        shot("tactics", "de", light),
        shot("tactics", "en", light),
    ];
    let mut asked = Asked {
        project: String::from("example.test/t"),
        declared: walks(&[("mate", "opened")]),
        all: true,
    };
    let answer = next(&asked, &pictures, &[]);
    let kinds = [
        (Kind::VariantInName, 4),
        (Kind::ScreenInNoFlow, 2),
        (Kind::StepWithoutPicture, 1),
    ];
    assert_eq!(answer.counts, BTreeMap::from(kinds));
    let listed: Vec<_> = (answer.tasks.iter())
        .map(|task| (task.kind, task.files.join(" ")))
        .collect();
    let flows = || String::from("lightbox.flows.json");
    assert_eq!(
        listed,
        [
            (Kind::VariantInName, String::from("out")),
            (Kind::ScreenInNoFlow, flows()),
            (Kind::StepWithoutPicture, flows()),
        ]
    );
    asked.all = false;
    let first = next(&asked, &pictures, &[]);
    assert_eq!(first.tasks, answer.tasks[..1]);
    assert_eq!(first.counts, answer.counts);
}
