//! Regression tests for `against()` commit-recency ordering (ADR 0006)
//! and `Request::Review` single-transaction atomicity (ADR 0005).

use std::path::PathBuf;

use agent_cli_runtime::File;
use lightbox_core::{Answer, Batch, Change, Image, Request};
use lightbox_service::{Process, answer};

struct Scratch(PathBuf);

impl Scratch {
    fn new(test: &str) -> Scratch {
        let name = format!("{}-{test}-{}", env!("CARGO_PKG_NAME"), std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    fn db(&self) -> PathBuf {
        self.0.join("lightbox.db")
    }

    fn process(&self) -> Process {
        let mut process = Process::new(Some(self.db()));
        // A factorium of this store's own that is not there: no
        // checkouts, whoever runs the test.
        process.tracker = Some(self.0.join("factorium").display().to_string());
        process
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn gif(seed: u8) -> Vec<u8> {
    let mut bytes = b"GIF89a\x04\0\x04\0".to_vec();
    bytes.push(seed);
    bytes
}

fn batch_at(commit: Option<&str>, ancestors: &[&str], seed: u8) -> Batch {
    Batch {
        worktree: "/w".into(),
        origin: "https://example.test/app.git".into(),
        branch: Some("main".into()),
        commit: commit.map(str::to_owned),
        ancestors: ancestors.iter().map(|s| (*s).to_owned()).collect(),
        told: Vec::new(),
        misplaced: Vec::new(),
        dirty: false,
        directories: vec!["out".into()],
        submitter: "t".into(),
        images: vec![Image {
            path: "out/a.gif".into(),
            file: File {
                part: "image".into(),
                name: "out/a.gif".into(),
                content_type: "image/gif".into(),
                bytes: gif(seed),
            },
            shot: None,
        }],
        declared: lightbox_core::Declared::default(),
    }
}

#[test]
fn against_measures_against_nearest_ancestor_commit_not_highest_batch_id() {
    let scratch = Scratch::new("ancestor-recency");
    let process = scratch.process();

    // C1 -> v1
    let Answer::Added(c1_first) = answer(
        &process,
        Request::Add {
            batch: batch_at(Some("c1"), &["c1"], 1),
            dry_run: false,
        },
    ) else {
        panic!("c1 first add failed");
    };
    assert_eq!(c1_first.images[0].outcome, Change::New);
    assert_eq!(c1_first.images[0].version, 1);

    // C2 (child of C1) -> v2
    let Answer::Added(c2) = answer(
        &process,
        Request::Add {
            batch: batch_at(Some("c2"), &["c2", "c1"], 2),
            dry_run: false,
        },
    ) else {
        panic!("c2 add failed");
    };
    assert_eq!(c2.images[0].outcome, Change::Changed);
    assert_eq!(c2.images[0].version, 2);
    assert_eq!(c2.images[0].against, Some(1));

    // C1 re-rendered late (higher batch.id than C2) -> v1
    let Answer::Added(c1_late) = answer(
        &process,
        Request::Add {
            batch: batch_at(Some("c1"), &["c1"], 1),
            dry_run: false,
        },
    ) else {
        panic!("c1 late add failed");
    };
    assert!(c1_late.batch > c2.batch);
    assert_eq!(c1_late.images[0].outcome, Change::Unchanged);
    assert_eq!(c1_late.images[0].version, 1);

    // C3 (child of C2) draws the same image as C2: must measure against C2 (v2), not late C1 (v1).
    let Answer::Added(c3) = answer(
        &process,
        Request::Add {
            batch: batch_at(Some("c3"), &["c3", "c2", "c1"], 2),
            dry_run: false,
        },
    ) else {
        panic!("c3 add failed");
    };
    assert_eq!(c3.images[0].outcome, Change::Unchanged);
    assert_eq!(c3.images[0].version, 2);
    assert_eq!(c3.images[0].against, Some(2));
}

#[test]
fn review_commits_awaited_batch_and_unsubmitted_review_atomically_with_one_batch_change() {
    let scratch = Scratch::new("review-atomic");
    let process = scratch.process();

    let Answer::Waiting(waiting) = answer(
        &process,
        Request::Review {
            batch: batch_at(Some("c1"), &["c1"], 1),
        },
    ) else {
        panic!("review did not answer Waiting");
    };

    let conn = rusqlite::Connection::open(scratch.db()).unwrap();
    let awaited: i64 = conn
        .query_row(
            "SELECT awaited FROM batches WHERE id = ?1",
            [waiting.batch],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(awaited, 1);

    let (review_batch, submitted_at, delivery): (Option<i64>, Option<i64>, String) = conn
        .query_row(
            "SELECT batch, submitted_at, delivery FROM reviews WHERE id = ?1",
            [waiting.waiting],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(review_batch, Some(waiting.batch));
    assert_eq!(submitted_at, None);
    assert_eq!(delivery, "pending");

    let changes = answer(
        &process,
        Request::Changes(serde_json::from_value(serde_json::json!({})).unwrap()),
    );
    let json = serde_json::to_value(&changes).unwrap();
    let list = json["changes"].as_array().expect("changes array");
    let batch_changes: Vec<&serde_json::Value> =
        list.iter().filter(|c| c["kind"] == "batch").collect();
    assert_eq!(
        batch_changes.len(),
        1,
        "Request::Review must emit one batch change (awaited: true), got: {batch_changes:#?}"
    );
    assert!(batch_changes[0]["from"].is_null());
    assert_eq!(batch_changes[0]["to"]["id"], waiting.batch);
    assert_eq!(batch_changes[0]["to"]["awaited"], true);

    let review_changes: Vec<&serde_json::Value> =
        list.iter().filter(|c| c["kind"] == "review").collect();
    assert_eq!(review_changes.len(), 1, "{review_changes:#?}");
    assert!(review_changes[0]["from"].is_null());
    assert_eq!(review_changes[0]["to"]["id"], waiting.waiting);
    assert_eq!(review_changes[0]["to"]["batch"], waiting.batch);
    assert!(review_changes[0]["to"]["submitted_at"].is_null());
}
