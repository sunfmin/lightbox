//! What `deleted` answers of pictures a run of their directory no longer
//! draws (ADR 0016), read in-process from a store of the test's own.

use agent_cli_runtime::File;
use lightbox_core::{Answer, Batch, Image, Request};
use lightbox_service::{Process, answer};

/// A GIF of 4 by 4, as far as its header says, its last byte `seed`.
fn gif(seed: u8) -> Vec<u8> {
    let mut bytes = b"GIF89a\x04\0\x04\0".to_vec();
    bytes.push(seed);
    bytes
}

/// A whole run of the directory `out`: the pictures `paths`, none named by
/// a manifest.
fn run(paths: &[&str]) -> Request {
    let image = |(at, path): (usize, &&str)| Image {
        path: (*path).into(),
        file: File {
            part: "image".into(),
            name: (*path).into(),
            content_type: "image/gif".into(),
            bytes: gif(at as u8),
        },
        shot: None,
    };
    let batch = Batch {
        worktree: "/w".into(),
        origin: "https://example.test/app.git".into(),
        branch: None,
        commit: None,
        ancestors: Vec::new(),
        told: Vec::new(),
        misplaced: Vec::new(),
        dirty: false,
        directories: vec!["out".into()],
        submitter: "t".into(),
        images: paths.iter().enumerate().map(image).collect(),
        declared: lightbox_core::Declared::default(),
    };
    Request::Add {
        batch,
        dry_run: false,
    }
}

/// The process of a store in `dir`, its factorium one of the test's own
/// that is not there: no checkouts, whoever runs the test.
fn process(dir: &std::path::Path) -> Process {
    let mut process = Process::new(Some(dir.join("lightbox.db")));
    process.tracker = Some(dir.join("factorium").display().to_string());
    process
}

#[test]
fn a_picture_no_manifest_names_is_deleted_under_its_directory() {
    let name = format!("{}-deleted-{}", env!("CARGO_PKG_NAME"), std::process::id());
    let dir = std::env::temp_dir().join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let process = process(&dir);
    for paths in [&["out/a.gif", "out/b.gif"][..], &["out/a.gif"]] {
        let added = answer(&process, run(paths));
        assert!(matches!(added, Answer::Added(_)), "{added:?}");
    }
    let project = String::from("example.test/app");
    let deleted = answer(&process, Request::Deleted { project });
    let _ = std::fs::remove_dir_all(&dir);
    let Answer::Deleted(deleted) = deleted else {
        panic!("deleted answers what is deleted: {deleted:?}");
    };
    assert!(deleted.screens.is_empty(), "{deleted:?}");
    let directories: Vec<(&str, Vec<&str>)> = (deleted.directories.iter())
        .map(|group| {
            let paths = group.pictures.iter().map(|picture| picture.path.as_str());
            (group.directory.as_str(), paths.collect())
        })
        .collect();
    assert_eq!(directories, [("out", vec!["out/b.gif"])]);
}

#[test]
fn the_pictures_dropped_last_are_listed_first_and_those_dropped_together_by_path() {
    let name = format!("{}-dropped-{}", env!("CARGO_PKG_NAME"), std::process::id());
    let dir = std::env::temp_dir().join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let process = process(&dir);
    let all = &["out/a.gif", "out/b.gif", "out/d.gif", "out/c.gif"][..];
    for paths in [all, &["out/a.gif", "out/b.gif"], &["out/a.gif"]] {
        let added = answer(&process, run(paths));
        assert!(matches!(added, Answer::Added(_)), "{added:?}");
    }
    let project = String::from("example.test/app");
    let deleted = answer(&process, Request::Deleted { project });
    let _ = std::fs::remove_dir_all(&dir);
    let Answer::Deleted(deleted) = deleted else {
        panic!("deleted answers what is deleted: {deleted:?}");
    };
    let paths: Vec<&str> = (deleted.directories.iter())
        .flat_map(|group| group.pictures.iter().map(|picture| picture.path.as_str()))
        .collect();
    assert_eq!(paths, ["out/b.gif", "out/c.gif", "out/d.gif"]);
}

#[test]
fn an_out_of_order_older_commit_in_a_detached_worktree_does_not_delete_newer_pictures_or_flows() {
    let name = format!(
        "{}-out-of-order-{}",
        env!("CARGO_PKG_NAME"),
        std::process::id()
    );
    let dir = std::env::temp_dir().join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("lightbox.db");
    let process = process(&dir);

    let flow = lightbox_core::Flow {
        name: "onboarding".into(),
        description: "welcome".into(),
        steps: vec![lightbox_core::Step {
            name: "Home".into(),
            description: "Start".into(),
            screen: "home".into(),
            state: "start".into(),
        }],
    };
    let make = |origin: &str,
                commit: Option<&str>,
                ancestors: &[&str],
                paths: &[&str],
                flows: Option<Vec<lightbox_core::Flow>>| {
        let image = |(at, path): (usize, &&str)| Image {
            path: (*path).into(),
            file: File {
                part: "image".into(),
                name: (*path).into(),
                content_type: "image/gif".into(),
                bytes: gif(at as u8),
            },
            shot: None,
        };
        Request::Add {
            batch: Batch {
                worktree: "/w".into(),
                origin: origin.into(),
                branch: None,
                commit: commit.map(str::to_owned),
                ancestors: ancestors.iter().map(|s| (*s).to_owned()).collect(),
                told: Vec::new(),
                misplaced: Vec::new(),
                dirty: false,
                directories: vec!["out".into()],
                submitter: "t".into(),
                images: paths.iter().enumerate().map(image).collect(),
                declared: lightbox_core::Declared {
                    flows,
                    ..lightbox_core::Declared::default()
                },
            },
            dry_run: false,
        }
    };

    // Another project in the same detached worktree must not leak into descends.
    let other = answer(
        &process,
        make(
            "https://example.test/other.git",
            None,
            &[],
            &["out/x.gif"],
            None,
        ),
    );
    let Answer::Added(other) = other else {
        panic!("other project added: {other:?}");
    };

    // Newer commit C_new draws a.gif + b.gif and declares flow `onboarding`.
    let newer = answer(
        &process,
        make(
            "https://example.test/app.git",
            Some("c_new"),
            &["c_new", "c_old"],
            &["out/a.gif", "out/b.gif"],
            Some(vec![flow.clone()]),
        ),
    );
    let Answer::Added(newer) = newer else {
        panic!("newer added: {newer:?}");
    };

    // Older commit C_old rendered later in the same detached worktree lacks b.gif and the flow.
    let older = answer(
        &process,
        make(
            "https://example.test/app.git",
            Some("c_old"),
            &["c_old"],
            &["out/a.gif"],
            Some(Vec::new()),
        ),
    );
    let Answer::Added(older) = older else {
        panic!("older added: {older:?}");
    };

    let conn = rusqlite::Connection::open(&db).unwrap();
    let older_descends: String = conn
        .query_row(
            "SELECT descends FROM batches WHERE id = ?1",
            [older.batch],
            |row| row.get(0),
        )
        .unwrap();
    let older_descends: Vec<i64> = serde_json::from_str(&older_descends).unwrap();
    assert!(
        !older_descends.contains(&newer.batch) && !older_descends.contains(&other.batch),
        "older commit's descends must exclude newer batch {} and other project's batch {}: {older_descends:?}",
        newer.batch,
        other.batch
    );

    let project = String::from("example.test/app");
    let Answer::Deleted(deleted) = answer(
        &process,
        Request::Deleted {
            project: project.clone(),
        },
    ) else {
        panic!("deleted answers what is deleted");
    };
    assert!(
        deleted.directories.is_empty() && deleted.screens.is_empty() && deleted.flows.is_empty(),
        "out-of-order older commit must not delete newer pictures or flows: {deleted:?}"
    );

    // A commit that genuinely descends from C_new still deletes b.gif and the flow.
    let next = answer(
        &process,
        make(
            "https://example.test/app.git",
            Some("c_next"),
            &["c_next", "c_new", "c_old"],
            &["out/a.gif"],
            Some(Vec::new()),
        ),
    );
    assert!(matches!(next, Answer::Added(_)), "{next:?}");
    let Answer::Deleted(deleted) = answer(&process, Request::Deleted { project }) else {
        panic!("deleted answers what is deleted");
    };
    let _ = std::fs::remove_dir_all(&dir);
    let dropped_pics: Vec<&str> = deleted
        .directories
        .iter()
        .flat_map(|g| g.pictures.iter().map(|p| p.path.as_str()))
        .collect();
    assert_eq!(dropped_pics, ["out/b.gif"]);
    assert_eq!(deleted.flows.len(), 1);
    assert_eq!(deleted.flows[0].flow.name, flow.name);
}
