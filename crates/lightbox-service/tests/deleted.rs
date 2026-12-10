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

#[test]
fn a_picture_no_manifest_names_is_deleted_under_its_directory() {
    let name = format!("{}-deleted-{}", env!("CARGO_PKG_NAME"), std::process::id());
    let dir = std::env::temp_dir().join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let process = Process {
        db: Some(dir.join("lightbox.db")),
    };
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
    let process = Process {
        db: Some(dir.join("lightbox.db")),
    };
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
