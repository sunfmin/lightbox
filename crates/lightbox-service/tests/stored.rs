//! What a store written before a migration step reads as after it.

use lightbox_core::STEPS;
use rusqlite::Connection;

/// The step that records the directories a batch speaks for (ADR 0016).
fn speaks() -> usize {
    let adds = |step: &&str| step.contains("ADD COLUMN directories");
    STEPS.iter().position(|step| adds(&step)).unwrap()
}

#[test]
fn a_batch_stored_before_speaks_for_its_directory_only_when_its_run_was_whole_for_certain() {
    let store = Connection::open_in_memory().unwrap();
    for step in &STEPS[..speaks()] {
        store.execute_batch(step).unwrap();
    }
    store
        .execute(
            "INSERT INTO projects (id, origin) VALUES (1, 'host/app')",
            [],
        )
        .unwrap();
    // Each batch: its submitter, and the pictures it drew.
    let batches: [(&str, &[&str]); 9] = [
        ("phone", &["out/zh/a.png", "out/zh/b.png", "out/zh/old.png"]),
        // Part of the suite, never drawn again alone.
        ("phone", &["out/zh/a.png"]),
        // Drawn twice, but the next batch draws b, which it lacks.
        ("mac", &["out/zh/a.png", "out/zh/old.png"]),
        ("mac", &["out/zh/a.png", "out/zh/old.png"]),
        // The whole suite without old, twice.
        ("phone", &["out/zh/a.png", "out/zh/b.png"]),
        ("phone", &["out/zh/a.png", "out/zh/b.png"]),
        // The same pictures by two submitters, then pictures of two
        // directories whose only common one is the root.
        ("one", &["docs/x/a.png", "docs/y/b.png"]),
        ("two", &["docs/x/a.png", "docs/y/b.png"]),
        ("two", &["docs/x/a.png", "docs/y/b.png"]),
    ];
    for (id, (submitter, paths)) in (1..).zip(batches) {
        let batch =
            "INSERT INTO batches (id, worktree, created_at, submitter) VALUES (?1, 'w', 0, ?2)";
        store.execute(batch, (id, submitter)).unwrap();
        for path in paths {
            store
                .execute(
                    "INSERT OR IGNORE INTO images (project, path) VALUES (1, ?1)",
                    [path],
                )
                .unwrap();
            store
                .execute(
                    "INSERT OR IGNORE INTO versions (image, seq, sha256, width, height)
                     SELECT id, 1, 'aa', 1, 1 FROM images WHERE path = ?1",
                    [path],
                )
                .unwrap();
            store
                .execute(
                    "INSERT INTO batch_images (batch, image, version, outcome)
                     SELECT ?1, i.id, v.id, 'new' FROM images i JOIN versions v ON v.image = i.id
                     WHERE i.path = ?2",
                    (id, path),
                )
                .unwrap();
        }
    }
    store.execute_batch(STEPS[speaks()]).unwrap();
    let mut statement = store
        .prepare("SELECT directories FROM batches ORDER BY id")
        .unwrap();
    let read = statement.query_map([], |row| row.get(0)).unwrap();
    let directories: Vec<String> = read.map(Result::unwrap).collect();
    let (none, zh, docs) = ("[]", r#"["out/zh"]"#, r#"["docs"]"#);
    assert_eq!(
        directories,
        [none, none, none, none, zh, none, none, docs, none]
    );
    let descends: String = store
        .query_row("SELECT descends FROM batches WHERE id = 4", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(descends, "[1,2,3]");
}
