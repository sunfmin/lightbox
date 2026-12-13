//! What a command answers when the store refuses it, or it names what
//! cannot be taken or is not there, and that it then records nothing.

use agent_cli_runtime::File;
use lightbox_core::{Answer, Batch, Image, Request, Review, Text, TextJudged, TextVerdict};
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
        let mut process = Process::new(Some(self.0.join("lightbox.db")));
        // A factorium of this store's own that is not there: no
        // checkouts, whoever runs the test.
        process.tracker = Some(self.0.join("factorium").display().to_string());
        process
    }

    /// `request`, answered on this store.
    fn answer(&self, request: Request) -> Answer {
        answer(&self.process(), request)
    }

    /// `add` of one new picture.
    fn add(&self) -> Answer {
        let batch = batch(&[("a.gif", GIF)]);
        let dry_run = false;
        self.answer(Request::Add { batch, dry_run })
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

/// A GIF of 4 by 4, as far as its header says.
const GIF: &[u8] = b"GIF89a\x04\0\x04\0";

/// A batch of the pictures `images`, each its path and its bytes.
fn batch(images: &[(&str, &[u8])]) -> Batch {
    let image = |&(path, bytes): &(&str, &[u8])| Image {
        path: path.into(),
        file: File {
            part: "image".into(),
            name: path.into(),
            content_type: "image/gif".into(),
            bytes: bytes.to_vec(),
        },
        shot: None,
    };
    Batch {
        worktree: "/w".into(),
        origin: "https://example.test/app.git".into(),
        branch: None,
        commit: None,
        ancestors: Vec::new(),
        told: Vec::new(),
        misplaced: Vec::new(),
        dirty: false,
        directories: Vec::new(),
        submitter: "t".into(),
        images: images.iter().map(image).collect(),
        declared: lightbox_core::Declared::default(),
    }
}

/// Each fault `answer` refuses with: its code and its message.
fn faults(answer: &Answer) -> Vec<(String, String)> {
    let printed = serde_json::to_value(answer).unwrap();
    let faults = printed["faults"].as_array().expect("its faults").iter();
    let text = |value: &serde_json::Value| value.as_str().unwrap().to_owned();
    faults
        .map(|fault| (text(&fault["code"]), text(&fault["message"])))
        .collect()
}

/// A fault as [`faults`] reads it.
fn fault(code: &str, message: &str) -> (String, String) {
    (code.into(), message.into())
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

#[cfg(unix)]
#[test]
fn a_failed_blob_write_names_and_removes_the_partial_file_before_retry() {
    let scratch = Scratch::new("blob-write");
    let batch = batch(&[("a.gif", GIF)]);
    let Answer::Added(plan) = scratch.answer(Request::Add {
        batch,
        dry_run: true,
    }) else {
        panic!("dry run refused");
    };
    let blobs = scratch.0.join("blobs");
    std::fs::create_dir(&blobs).unwrap();
    let name = &plan.images[0].sha256;
    let (pid, thread) = (std::process::id(), std::thread::current().id());
    let partial = blobs.join(format!(".{name}.{pid}.{thread:?}"));
    // A dangling link into a missing directory makes creation fail even as root.
    std::os::unix::fs::symlink("missing/file", &partial).unwrap();
    let why = std::fs::File::create(&partial).unwrap_err();
    let told = format!("the store: {}: {why}", partial.display());
    assert_eq!(error(&scratch.add()), told);
    assert!(std::fs::read_dir(&blobs).unwrap().next().is_none());
    assert!(matches!(scratch.add(), Answer::Added(_)));
}

#[test]
fn languages_reports_a_missing_settings_row() {
    let scratch = Scratch::new("settings");
    let read = || scratch.answer(Request::Languages { choose: None });
    assert!(matches!(read(), Answer::Languages(_)));
    rusqlite::Connection::open(scratch.0.join("lightbox.db"))
        .unwrap()
        .execute("DELETE FROM settings", [])
        .unwrap();
    assert_eq!(
        error(&read()),
        "the store: the store holds no row of settings"
    );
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

#[test]
fn pictures_of_no_size_are_refused_each_named_and_none_beside_them_is_recorded() {
    let scratch = Scratch::new("bad");
    let batch = batch(&[
        ("a.gif", GIF),
        ("b.gif", b"GIF89a"),
        ("c.png", b"<svg/>"),
        (
            "zero-w.png",
            b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\0\0\0\0\x14",
        ),
        (
            "no-ihdr.png",
            b"\x89PNG\r\n\x1a\n\0\0\0\x0dtEXt\0\0\0\x14\0\0\0\x14",
        ),
        ("zero-h.gif", b"GIF89a\x04\0\0\0"),
        (
            "zero-w.jpg",
            b"\xff\xd8\xff\xc0\x00\x11\x08\x00\x14\x00\x00\x03",
        ),
        (
            "zero-h.webp",
            b"RIFF\0\0\0\0WEBPVP8 \0\0\0\0\0\0\0\x9d\x01\x2a\x14\0\0\0",
        ),
    ]);
    let bad = |path: &str| {
        let message = format!("{path} is not a png, jpeg, webp or gif lightbox can read");
        fault("bad_image", &message)
    };
    let dry_run = false;
    // `review` adds its batch first: it waits for nobody on a refusal.
    for request in [
        Request::Add {
            batch: batch.clone(),
            dry_run,
        },
        Request::Review { batch },
    ] {
        assert_eq!(
            faults(&scratch.answer(request)),
            [
                bad("b.gif"),
                bad("c.png"),
                bad("zero-w.png"),
                bad("no-ihdr.png"),
                bad("zero-h.gif"),
                bad("zero-w.jpg"),
                bad("zero-h.webp"),
            ]
        );
    }
    scratch.answer(Request::DbExport);
    assert_eq!(scratch.rows(), 0);
}

#[test]
fn an_origin_that_names_no_project_is_refused_for_pictures_and_for_a_text_item() {
    let scratch = Scratch::new("origin");
    let batch = Batch {
        origin: " ".into(),
        ..batch(&[("a.gif", GIF)])
    };
    let text = Text {
        worktree: batch.worktree.clone(),
        origin: batch.origin.clone(),
        branch: None,
        commit: None,
        submitter: "t".into(),
        title: "The total is in yen".into(),
        body: String::new(),
        image: None,
    };
    let dry_run = false;
    let message = "/w is in the repo /w, which has no remote origin";
    for request in [Request::Add { batch, dry_run }, Request::AddText { text }] {
        let refused = scratch.answer(request);
        assert_eq!(faults(&refused), [fault("no_origin", message)]);
    }
}

#[test]
fn a_review_of_a_batch_and_a_text_not_there_names_both_and_one_not_there_is_not_awaited() {
    let scratch = Scratch::new("absent");
    let judged = TextJudged {
        text: 8,
        verdict: TextVerdict::Accept,
        note: String::new(),
    };
    let review = Review {
        batch: Some(7),
        summary: "fine".into(),
        images: Vec::new(),
        texts: vec![judged],
    };
    let absent = |what: &str| fault("not_found", &format!("{what} is not in the store"));
    let refused = scratch.answer(Request::Submit { review });
    assert_eq!(faults(&refused), [absent("batch 7"), absent("text 8")]);
    // Nothing was kept: the first review is not there either.
    let refused = scratch.answer(Request::Awaited { review: 1 });
    assert_eq!(faults(&refused), [absent("review 1")]);
}

#[test]
fn a_store_that_is_no_database_is_told_by_each_command_and_is_doctor_s_first_finding() {
    let scratch = Scratch::new("garbled");
    std::fs::write(scratch.0.join("lightbox.db"), "no database, ".repeat(99)).unwrap();
    let told = error(&scratch.answer(Request::DbExport));
    let told = told.as_str().expect("its error");
    assert!(told.contains("not a database"), "{told}");
    let project = String::from("example.test/app");
    for request in [Request::Deliver { review: 1 }, Request::Deleted { project }] {
        assert_eq!(error(&scratch.answer(request)), told);
    }
    let doctor = serde_json::to_value(scratch.answer(Request::Doctor)).unwrap();
    assert_eq!(doctor["findings"][0]["finding"], told, "{doctor}");
    assert!(doctor["store"].is_null(), "{doctor}");
}

#[test]
fn doctor_counts_no_blob_still_being_written() {
    let scratch = Scratch::new("partial");
    assert!(matches!(scratch.add(), Answer::Added(_)));
    std::fs::write(scratch.0.join("blobs/.half"), "half of it").unwrap();
    let doctor = serde_json::to_value(scratch.answer(Request::Doctor)).unwrap();
    let store = &doctor["store"];
    assert_eq!(
        (&store["blobs"], &store["blob_bytes"]),
        (&1.into(), &10.into())
    );
}

#[test]
fn a_picture_past_the_versions_the_store_can_count_is_refused_and_records_nothing() {
    let scratch = Scratch::new("count");
    let added = scratch.add();
    assert!(error(&added).is_null(), "{added:?}");
    let recorded = scratch.rows();
    // Its one version numbered the last the store can count.
    rusqlite::Connection::open(scratch.0.join("lightbox.db"))
        .unwrap()
        .execute("UPDATE versions SET seq = ?1", [i64::MAX])
        .unwrap();
    let batch = batch(&[("a.gif", b"GIF89a\x08\0\x04\0")]);
    let dry_run = false;
    let changed = scratch.answer(Request::Add { batch, dry_run });
    let told = "the store: a.gif has as many versions as the store can count";
    assert_eq!(error(&changed), told);
    assert_eq!(scratch.rows(), recorded);
}
