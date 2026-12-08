//! What `add` answers when its store refuses a write, and that it then
//! records nothing.

use agent_cli_runtime::File;
use lightbox_core::{Answer, Batch, Image, Request};
use lightbox_service::{Process, answer};
use std::path::{Path, PathBuf};

/// A directory of one test's own, its store in it, removed when it ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(test: &str) -> Scratch {
        let name = format!("{}-{test}-{}", env!("CARGO_PKG_NAME"), std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    fn process(&self) -> Process {
        Process {
            db: Some(self.0.join("lightbox.db")),
        }
    }

    /// `add` of one new picture.
    fn add(&self) -> Answer {
        let batch = Batch {
            worktree: "/w".into(),
            origin: "https://example.test/app.git".into(),
            branch: None,
            commit: None,
            ancestors: Vec::new(),
            dirty: false,
            directories: Vec::new(),
            submitter: "t".into(),
            images: vec![Image {
                path: "a.gif".into(),
                file: File {
                    part: "image".into(),
                    name: "a.gif".into(),
                    content_type: "image/gif".into(),
                    bytes: b"GIF89a\x04\0\x04\0".to_vec(),
                },
                shot: None,
            }],
            flows: None,
        };
        let dry_run = false;
        answer(&self.process(), Request::Add { batch, dry_run })
    }

    /// The rows of the tables `add` writes.
    fn rows(&self) -> i64 {
        let store = rusqlite::Connection::open(self.0.join("lightbox.db")).unwrap();
        let all = "SELECT (SELECT count(*) FROM projects) + (SELECT count(*) FROM batches)
            + (SELECT count(*) FROM images) + (SELECT count(*) FROM versions)
            + (SELECT count(*) FROM batch_images)";
        store.query_row(all, [], |row| row.get(0)).unwrap()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The error `answer` refuses with, as it is printed.
fn error(answer: &Answer) -> serde_json::Value {
    serde_json::to_value(answer).unwrap()["error"].take()
}

#[test]
fn a_blob_the_file_system_refuses_is_told_by_its_path_and_records_nothing() {
    let scratch = Scratch::new("blob");
    // A file where the blobs' directory goes: none can be made there.
    let blobs: &Path = &scratch.0.join("blobs");
    std::fs::write(blobs, "").unwrap();
    let why = std::fs::create_dir_all(blobs).unwrap_err();
    let told = format!("the store: {}: {why}", blobs.display());
    assert_eq!(error(&scratch.add()), told);
    assert_eq!(scratch.rows(), 0);
}

#[test]
fn a_row_sqlite_refuses_is_told_in_its_words_and_records_nothing() {
    let scratch = Scratch::new("row");
    // The store made, then the last row `add` writes refused.
    let made = answer(&scratch.process(), Request::DbExport);
    assert!(matches!(made, Answer::Exported { .. }), "{made:?}");
    rusqlite::Connection::open(scratch.0.join("lightbox.db"))
        .unwrap()
        .execute_batch(
            "CREATE TRIGGER refuse BEFORE INSERT ON batch_images
             BEGIN SELECT RAISE(ABORT, 'no room for the row'); END",
        )
        .unwrap();
    assert_eq!(error(&scratch.add()), "the store: no room for the row");
    assert_eq!(scratch.rows(), 0);
}
