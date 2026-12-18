//! The real binary: what it prints on stdout and how it exits.
//!
//! With `LIGHTBOX_SERVER` set, every command runs on that server, the store
//! its own: `gate.sh` runs these tests again so, from the client build and
//! from the all-in-one build, and they answer as they do in-process. The
//! repos and the images stay this process's: the binary reads them and
//! sends the images.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The binary cargo built for these tests.
const BINARY: &str = env!("CARGO_BIN_EXE_lightbox");

/// The environment variable that says where the store is.
const DB: &str = "LIGHTBOX_DB";

/// The environment variable that names the server the tests run on, when
/// they run on one.
const SERVER: &str = "LIGHTBOX_SERVER";

/// A directory of one test's own, removed when it ends: its store, as
/// `LIGHTBOX_DB` holds it (a server, its own), and its repos.
struct Scratch(PathBuf);

impl Scratch {
    fn new(test: &str) -> Scratch {
        let name = format!("{}-{test}-{}", env!("CARGO_PKG_NAME"), std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        Scratch(dir.canonicalize().expect("the scratch directory's path"))
    }

    /// The store's file.
    fn db(&self) -> PathBuf {
        self.0.join("store").join("lightbox.db")
    }

    /// The blobs beside the store, by name: none when the tests run on a
    /// server, whose store this process cannot see.
    fn blobs(&self) -> Option<Vec<String>> {
        if std::env::var_os(SERVER).is_some() {
            return None;
        }
        let dir = self.0.join("store").join("blobs");
        let names = std::fs::read_dir(dir).into_iter().flatten().flatten();
        let mut names: Vec<String> = names
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        Some(names)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The binary, to run with `args` in `dir`, git kept from the user's
/// configuration and from any repo above the scratch directory.
fn binary(scratch: &Scratch, args: &[&str]) -> Command {
    binary_at(Path::new(BINARY), scratch, args)
}

/// As [`binary`], the binary at `program`.
fn binary_at(program: &Path, scratch: &Scratch, args: &[&str]) -> Command {
    let mut command = Command::new(program);
    // Its own home and PATH: no LaunchAgent or tracker this machine has
    // installed reaches a test unless the test puts one on its PATH.
    let home = scratch.0.join("home");
    command
        .args(args)
        .env(DB, scratch.db())
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin");
    isolated(&mut command, scratch);
    command
}

/// `command`, git in it reading no configuration but the repo's own, and
/// no repo above `scratch`.
fn isolated(command: &mut Command, scratch: &Scratch) {
    command
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CEILING_DIRECTORIES", &scratch.0);
}

/// Runs `command`: its stdout, as JSON, and its exit code.
fn run(mut command: Command) -> (serde_json::Value, i32) {
    let output = command.output().expect("the binary runs");
    let stdout = String::from_utf8(output.stdout).expect("stdout is UTF-8");
    let answer = serde_json::from_str(&stdout).expect("one JSON object");
    (answer, output.status.code().expect("the binary exits"))
}

/// Runs `git` with `args` in `dir`: what it printed, trimmed.
fn git(scratch: &Scratch, dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir).args(args);
    isolated(&mut command, scratch);
    let output = command
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.test")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.test")
        .output()
        .expect("git runs");
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// A value no other test, and no other run, writes: a server's store is
/// shared by every test.
fn unique(test: &str) -> String {
    let nanos = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
    format!("{test}-{}-{nanos}", std::process::id())
}

/// A repo at `scratch/<name>` with one commit, its origin `origin`.
fn repo(scratch: &Scratch, name: &str, origin: Option<&str>) -> PathBuf {
    let dir = scratch.0.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    git(scratch, &dir, &["init", "-q", "-b", "main"]);
    if let Some(origin) = origin {
        git(scratch, &dir, &["remote", "add", "origin", origin]);
    }
    git(
        scratch,
        &dir,
        &["commit", "-q", "--allow-empty", "-m", "first"],
    );
    dir
}

/// A PNG `width` by `height` as far as its header says, `salt` after it so
/// its content is its own.
fn png(width: u32, height: u32, salt: &str) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
    bytes.extend(salt.as_bytes());
    bytes
}

/// Writes `bytes` at `dir/path`, its directories made.
fn write(dir: &Path, path: &str, bytes: &[u8]) -> PathBuf {
    let file = dir.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, bytes).unwrap();
    file
}

/// `lightbox add` of `paths`, with `flags`: its answer and exit code.
fn add(scratch: &Scratch, paths: &[&Path], flags: &[&str]) -> (serde_json::Value, i32) {
    let mut command = binary(scratch, &[&["add"][..], flags].concat());
    command.args(paths);
    run(command)
}

/// The store, exported.
fn export(scratch: &Scratch) -> serde_json::Value {
    let (answer, code) = run(binary(scratch, &["db", "export"]));
    assert_eq!(code, 0, "{answer}");
    answer
}

/// The rows of `table` in `export`, whole.
fn rows<'a>(export: &'a serde_json::Value, table: &str) -> &'a Vec<serde_json::Value> {
    export["tables"][table].as_array().expect("the table")
}

/// The versions of the image at `path` of the project `project`, as
/// `(seq, sha256)`, oldest first.
fn history(export: &serde_json::Value, project: &str, path: &str) -> Vec<(i64, String)> {
    let mut projects = rows(export, "projects").iter();
    let Some(project) = projects.find(|row| row["origin"] == project) else {
        return Vec::new();
    };
    let mut images = rows(export, "images").iter();
    let image = images.find(|row| row["project"] == project["id"] && row["path"] == path);
    let Some(image) = image else {
        return Vec::new();
    };
    let versions = rows(export, "versions").iter();
    let mut versions: Vec<(i64, String)> = versions
        .filter(|row| row["image"] == image["id"])
        .map(|row| {
            let seq = row["seq"].as_i64().unwrap();
            (seq, row["sha256"].as_str().unwrap().to_owned())
        })
        .collect();
    versions.sort();
    versions
}

/// The outcome and version `answer` gives the image at `path`.
fn outcome(answer: &serde_json::Value, path: &str) -> (String, i64) {
    let images = answer["images"].as_array().expect("its images");
    let image = images.iter().find(|image| image["path"] == path);
    let image = image.unwrap_or_else(|| panic!("no image {path} in {answer}"));
    let outcome = image["outcome"].as_str().unwrap().to_owned();
    (outcome, image["version"].as_i64().unwrap())
}

#[test]
fn version_answers_the_release_it_was_built_as() {
    let output = Command::new(BINARY).arg("--version").output().unwrap();
    let version = option_env!("LIGHTBOX_RELEASE");
    let version = version.unwrap_or(env!("CARGO_PKG_VERSION"));
    let said = String::from_utf8(output.stdout).unwrap();
    let expected = format!("lightbox {version}\n");
    assert_eq!((said, output.status.code()), (expected, Some(0)));
}

#[test]
fn an_unknown_argument_is_refused_with_its_fix_and_exits_2() {
    let (answer, code) = run(binary(&Scratch::new("unknown"), &["doctor", "--nope"]));
    assert_eq!(code, 2);
    assert_eq!(answer["faults"][0]["code"], "usage");
    assert!(
        answer["error"].as_str().unwrap().contains("--nope"),
        "{answer}"
    );
    assert!(
        answer["faults"][0]["fix"]
            .as_str()
            .unwrap()
            .contains("--help"),
        "{answer}"
    );
}

#[test]
fn two_worktrees_of_one_origin_share_an_image_s_history() {
    let scratch = Scratch::new("worktrees");
    let name = unique("worktrees");
    // The same origin, written two ways: the project is one.
    let origin = format!("git@example.test:lightbox-tests/{name}.git");
    let project = format!("example.test/lightbox-tests/{name}");
    let main = repo(&scratch, "main", Some(&origin));
    let other = scratch.0.join("other");
    let other_path = other.to_str().unwrap();
    git(
        &scratch,
        &main,
        &["worktree", "add", "-q", "-b", "other", other_path],
    );
    write(&main, "shots/home.png", &png(4, 3, &name));
    let (answer, code) = add(&scratch, &[&main.join("shots")], &["--submitter", "test"]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(answer["project"], project.as_str(), "{answer}");
    assert_eq!(outcome(&answer, "shots/home.png"), ("new".to_owned(), 1));
    let first = answer["batch"].clone();
    let changed = write(&other, "shots/home.png", &png(4, 3, &format!("{name}-2")));
    // With no `--submitter`, the batch is the user's.
    let mut command = binary(&scratch, &["add"]);
    command.arg(&changed).env("USER", "someone");
    let (answer, code) = run(command);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(
        outcome(&answer, "shots/home.png"),
        ("changed".to_owned(), 2)
    );
    let seqs: Vec<i64> = history(&export(&scratch), &project, "shots/home.png")
        .into_iter()
        .map(|(seq, _)| seq)
        .collect();
    assert_eq!(seqs, [1, 2]);
    // Each batch records the worktree and branch it came from.
    let export = export(&scratch);
    let mut batch = rows(&export, "batches").iter();
    let batch = batch
        .find(|row| row["id"] == answer["batch"])
        .expect("its batch");
    let worktree = batch["worktree"].as_str().unwrap();
    assert_eq!(Path::new(worktree).canonicalize().unwrap(), other);
    assert_eq!(batch["branch"], "other", "{batch}");
    let head = git(&scratch, &other, &["rev-parse", "HEAD"]);
    assert_eq!(batch["commit_sha"], head.as_str(), "{batch}");
    // And who submitted it.
    assert_eq!(batch["submitter"], "someone", "{batch}");
    let first = rows(&export, "batches")
        .iter()
        .find(|row| row["id"] == first);
    assert_eq!(first.expect("its batch")["submitter"], "test");
}

/// `lightbox add` of the image at `path` in `dir`: its outcome, its
/// version and the version it was measured against.
fn added(scratch: &Scratch, dir: &Path, path: &str) -> (String, i64, Option<i64>) {
    let (answer, code) = add(scratch, &[&dir.join(path)], &[]);
    assert_eq!(code, 0, "{answer}");
    let (outcome, version) = outcome(&answer, path);
    let against = answer["images"][0]["against"].as_i64();
    (outcome, version, against)
}

/// A commit of nothing, `message`, on the branch checked out in `dir`.
fn commit(scratch: &Scratch, dir: &Path, message: &str) {
    git(
        scratch,
        dir,
        &["commit", "-q", "--allow-empty", "-m", message],
    );
}

#[test]
fn a_batch_is_measured_against_the_version_its_commit_descends_from_not_a_sibling_s() {
    let scratch = Scratch::new("ancestry");
    let name = unique("ancestry");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let main = repo(&scratch, "main", Some(&origin));
    let other = scratch.0.join("other");
    let other_path = other.to_str().unwrap();
    git(
        &scratch,
        &main,
        &["worktree", "add", "-q", "-b", "other", other_path],
    );
    // Sibling branches: each a commit of its own on the first.
    commit(&scratch, &main, "main's");
    commit(&scratch, &other, "other's");
    let path = "shots/home.png";
    let a = png(4, 3, &format!("{name}-a"));
    let b = png(4, 3, &format!("{name}-b"));
    write(&main, path, &a);
    write(&other, path, &b);
    // The first round: other's has no batch of its own to be measured
    // against, so it is against the latest, as before.
    let new = ("new".to_owned(), 1, None);
    assert_eq!(added(&scratch, &main, path), new);
    let changed = ("changed".to_owned(), 2, Some(1));
    assert_eq!(added(&scratch, &other, path), changed);
    // Each round after, each branch's own pictures are unchanged.
    for _ in 0..2 {
        assert_eq!(
            added(&scratch, &main, path),
            ("unchanged".to_owned(), 1, Some(1))
        );
        assert_eq!(
            added(&scratch, &other, path),
            ("unchanged".to_owned(), 2, Some(2))
        );
    }
    // A real change on main is changed there, against main's own version,
    // and other's stays unchanged.
    commit(&scratch, &main, "main's change");
    write(&main, path, &png(4, 3, &format!("{name}-a2")));
    assert_eq!(
        added(&scratch, &main, path),
        ("changed".to_owned(), 3, Some(1))
    );
    assert_eq!(
        added(&scratch, &other, path),
        ("unchanged".to_owned(), 2, Some(2))
    );
    // A branch off main's change, in a worktree of its own, is measured
    // against main's batch at its ancestor, though other's is newer.
    let feature = scratch.0.join("feature");
    let feature_path = feature.to_str().unwrap();
    git(
        &scratch,
        &main,
        &["worktree", "add", "-q", "-b", "feature", feature_path],
    );
    commit(&scratch, &feature, "feature's");
    write(&feature, path, &png(4, 3, &format!("{name}-a2")));
    assert_eq!(
        added(&scratch, &feature, path),
        ("unchanged".to_owned(), 3, Some(3))
    );
    // With no batch at an ancestor (main reset to the first commit), the
    // latest its own worktree and branch recorded, not other's newer one.
    git(&scratch, &main, &["reset", "-q", "--soft", "HEAD~2"]);
    assert_eq!(
        added(&scratch, &other, path),
        ("unchanged".to_owned(), 2, Some(2))
    );
    assert_eq!(
        added(&scratch, &main, path),
        ("unchanged".to_owned(), 3, Some(3))
    );
}
#[test]
fn images_of_two_worktrees_in_one_add_are_refused_each_worktree_named() {
    let scratch = Scratch::new("many");
    let name = unique("many");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let one = repo(&scratch, "one", Some(&origin));
    let two = repo(&scratch, "two", Some(&origin));
    let a = write(&one, "a.png", &png(1, 1, &format!("{name}-a")));
    let b = write(&two, "b.png", &png(1, 1, &format!("{name}-b")));
    let (answer, code) = add(&scratch, &[&a, &b], &[]);
    assert_eq!(code, 1, "{answer}");
    let fault = &answer["faults"][0];
    assert_eq!(fault["code"], "many_worktrees", "{answer}");
    let message = fault["message"].as_str().unwrap();
    for root in [&one, &two] {
        assert!(message.contains(root.to_str().unwrap()), "{fault}");
    }
    // So are directories said to be empty.
    let gone = [one.join("gone"), two.join("gone")];
    let (emptied, code) = add(&scratch, &[&gone[0], &gone[1]], &["--empty"]);
    assert_eq!((&emptied["faults"][0], code), (fault, 1), "{emptied}");
}

#[test]
fn an_image_up_to_256_mib_is_taken_and_one_past_it_refused_unread() {
    let scratch = Scratch::new("limit");
    let name = unique("limit");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    // Past 256 KiB, well within 256 MiB.
    let mut bytes = png(1, 1, &name);
    bytes.resize(300 * 1024, 0);
    let big = write(&dir, "big.png", &bytes);
    let (answer, code) = add(&scratch, &[&big], &["--dry-run"]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(outcome(&answer, "big.png"), ("new".to_owned(), 1));
    // One byte past the limit, a sparse file: refused before it is read.
    let past = write(&dir, "past.png", &png(1, 1, &name));
    let file = std::fs::OpenOptions::new().write(true).open(&past).unwrap();
    file.set_len(256 * 1024 * 1024 + 1).unwrap();
    let (answer, code) = add(&scratch, &[&past], &["--dry-run"]);
    assert_ne!(code, 0, "{answer}");
    let message = answer["faults"][0]["message"].as_str().unwrap();
    assert!(message.contains(past.to_str().unwrap()), "{answer}");
}

#[test]
fn re_adding_unchanged_files_makes_no_version_and_a_changed_one_makes_version_2() {
    let scratch = Scratch::new("versions");
    let name = unique("versions");
    let origin = format!("https://example.test/lightbox-tests/{name}.git");
    let project = format!("example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    write(&dir, "a.png", &png(10, 20, &format!("{name}-a")));
    write(&dir, "deep/b.png", &png(1, 1, &format!("{name}-b")));
    write(&dir, "notes.txt", b"not an image");
    let (first, code) = add(&scratch, &[&dir], &[]);
    assert_eq!(code, 0, "{first}");
    assert_eq!(first["images"].as_array().unwrap().len(), 2, "{first}");
    assert_eq!(outcome(&first, "a.png"), ("new".to_owned(), 1));
    let image = &first["images"][0];
    assert_eq!(
        (&image["width"], &image["height"]),
        (&10.into(), &20.into())
    );
    let (again, code) = add(&scratch, &[&dir], &[]);
    assert_eq!(code, 0, "{again}");
    assert_ne!(again["batch"], first["batch"], "one batch per add");
    assert_eq!(outcome(&again, "a.png"), ("unchanged".to_owned(), 1));
    assert_eq!(outcome(&again, "deep/b.png"), ("unchanged".to_owned(), 1));
    assert_eq!(history(&export(&scratch), &project, "a.png").len(), 1);
    write(&dir, "a.png", &png(10, 20, &format!("{name}-a2")));
    let (changed, code) = add(&scratch, &[&dir], &[]);
    assert_eq!(code, 0, "{changed}");
    assert_eq!(outcome(&changed, "a.png"), ("changed".to_owned(), 2));
    assert_eq!(outcome(&changed, "deep/b.png"), ("unchanged".to_owned(), 1));
    let export = export(&scratch);
    assert_eq!(history(&export, &project, "a.png").len(), 2);
    // The batch records what it saw: each image, unchanged ones too.
    let members = rows(&export, "batch_images").iter();
    let members = members.filter(|row| row["batch"] == again["batch"]);
    let outcomes: Vec<&serde_json::Value> = members.map(|row| &row["outcome"]).collect();
    assert_eq!(outcomes, ["unchanged", "unchanged"]);
}

#[test]
fn a_picture_no_pixel_of_which_differs_visibly_is_unchanged_against_the_version_kept() {
    let scratch = Scratch::new("unseen");
    let name = unique("unseen");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let project = format!("example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    // A 4 by 3 grey of `shade`, but for one pixel `off` brighter.
    let drawn = |shade: u8, off: u8| {
        let picture = image::RgbImage::from_fn(4, 3, |x, y| match (x, y) == (2, 1) {
            true => image::Rgb([shade + off, shade, shade]),
            false => image::Rgb([shade; 3]),
        });
        let mut bytes = std::io::Cursor::new(Vec::new());
        let written = picture.write_to(&mut bytes, image::ImageFormat::Png);
        written.expect("the picture");
        bytes.into_inner()
    };
    let added = |flags: &[&str]| {
        let (answer, code) = add(&scratch, &[&dir], flags);
        assert_eq!(code, 0, "{answer}");
        answer
    };
    write(&dir, "glass.png", &drawn(100, 0));
    let first = added(&[]);
    let kept = first["images"][0]["sha256"].clone();
    let blobs = scratch.blobs();
    // 24 of 255 off is under what an eye finds: that version, and nothing
    // written, with --dry-run or without.
    write(&dir, "glass.png", &drawn(100, 24));
    for flags in [&["--dry-run"][..], &[]] {
        let faint = added(flags);
        assert_eq!(outcome(&faint, "glass.png"), ("unchanged".into(), 1));
        let image = &faint["images"][0];
        assert_eq!((&image["against"], &image["sha256"]), (&1.into(), &kept));
    }
    assert_eq!(history(&export(&scratch), &project, "glass.png").len(), 1);
    assert_eq!(scratch.blobs(), blobs, "no blob written");
    // Each run is measured against the kept version, so faint steps do not
    // add up: 20 and 20 more is 40 off it.
    write(&dir, "glass.png", &drawn(120, 0));
    assert_eq!(outcome(&added(&[]), "glass.png"), ("unchanged".into(), 1));
    write(&dir, "glass.png", &drawn(140, 0));
    assert_eq!(outcome(&added(&[]), "glass.png"), ("changed".into(), 2));
    // One pixel 25 off is enough.
    write(&dir, "glass.png", &drawn(140, 25));
    assert_eq!(outcome(&added(&[]), "glass.png"), ("changed".into(), 3));
}

/// Every change `lightbox changes --since <cursor>` answers, each page
/// read until one answers none.
fn changes_since(scratch: &Scratch, cursor: &str) -> Vec<serde_json::Value> {
    let (mut cursor, mut changes) = (cursor.to_owned(), Vec::new());
    loop {
        let (page, code) = run(binary(scratch, &["changes", "--since", &cursor]));
        assert_eq!(code, 0, "{page}");
        let read = page["changes"].as_array().expect("its changes");
        if read.is_empty() {
            return changes;
        }
        changes.extend(read.iter().cloned());
        cursor = page["cursor"].as_str().expect("its cursor").to_owned();
    }
}

/// The value at `field` of a change's `to`, else of its `from`.
fn of<'a>(change: &'a serde_json::Value, field: &str) -> &'a serde_json::Value {
    match &change["to"] {
        serde_json::Value::Null => &change["from"][field],
        to => &to[field],
    }
}

#[test]
fn every_write_appends_its_change_a_dry_run_writes_nothing_and_changes_since_the_export_s_cursor_answers_them()
 {
    let scratch = Scratch::new("changes");
    let name = unique("changes");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let project = format!("example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let bytes = png(4, 4, &name);
    let file = write(&dir, "x.png", &bytes);
    let exported = export(&scratch);
    let cursor = exported["cursor"].as_str().expect("the export's cursor");
    assert!(!cursor.is_empty(), "{exported}");

    // A dry run answers its write, and writes no row and no blob.
    let blobs = scratch.blobs();
    let (dry, code) = add(&scratch, &[&file], &["--dry-run"]);
    assert_eq!(code, 0, "{dry}");
    assert_eq!(outcome(&dry, "x.png"), ("new".to_owned(), 1));
    let unwritten = export(&scratch);
    assert!(history(&unwritten, &project, "x.png").is_empty());
    let mut projects = rows(&unwritten, "projects").iter();
    assert!(!projects.any(|row| row["origin"] == project.as_str()));
    assert_eq!(scratch.blobs(), blobs, "a dry run wrote a blob");
    let (added, code) = add(&scratch, &[&file], &[]);
    assert_eq!(code, 0, "{added}");
    assert_eq!(
        dry["images"], added["images"],
        "a dry run answers its write"
    );
    let sha = added["images"][0]["sha256"].as_str().unwrap().to_owned();
    if let Some(blobs) = scratch.blobs() {
        assert_eq!(blobs, std::slice::from_ref(&sha));
        let blob = scratch.0.join("store").join("blobs").join(&sha);
        assert_eq!(std::fs::read(blob).unwrap(), bytes);
    }
    let batch = added["batch"].as_i64().unwrap();
    let after = export(&scratch);
    assert_eq!(history(&after, &project, "x.png"), [(1, sha)]);
    let mut images = rows(&after, "images").iter();
    let image = images.find(|row| {
        row["path"] == "x.png" && {
            let projects = rows(&after, "projects");
            projects
                .iter()
                .any(|p| p["id"] == row["project"] && p["origin"] == project.as_str())
        }
    });
    let image = image.expect("the image")["id"].clone();
    let mut versions = rows(&after, "versions").iter();
    let version = versions
        .find(|row| row["image"] == image)
        .expect("its version")["id"]
        .clone();

    // No factorium on its PATH: the review is not delivered, which is a
    // change all the same.
    let review = serde_json::json!({
        "kind": "lightbox.review", "version": 1, "batch": batch, "summary": "one thing",
        "images": [{"image": image, "version": 1, "verdict": "needs_change",
            "comments": [{"geometry": {"shape": "point", "x": 1, "y": 1}, "text": "this"}]}],
    });
    let mut submitting = binary(&scratch, &["submit", "-"]);
    submitting.env("PATH", "/usr/bin:/bin");
    let (submitted, code) = submit(submitting, &review);
    assert_eq!(code, 0, "{submitted}");
    let id = submitted["review"].as_i64().unwrap();
    let comment = submitted["comments"][0].as_i64().unwrap();
    let (read, code) = run(binary(&scratch, &["feedback", &id.to_string()]));
    assert_eq!(code, 0, "{read}");
    for _ in 0..2 {
        // Marked done again with the same note, it is as it was: no change.
        let done = ["done", &comment.to_string(), "--note", "fixed"];
        let (marked, code) = run(binary(&scratch, &done));
        assert_eq!(code, 0, "{marked}");
    }

    // The store's own writes, and other tests' on a shared server, are not
    // this test's: only its batch, versions, review, verdict, comment and looks.
    let verdict = format!("{id}:{version}");
    let (batch_id, version_id) = (batch.to_string(), version.to_string());
    let changes: Vec<serde_json::Value> = changes_since(&scratch, cursor)
        .into_iter()
        .filter(|change| match change["kind"].as_str().unwrap() {
            "batch" => change["id"] == batch_id.as_str(),
            "version" => of(change, "project") == project.as_str(),
            "review" => of(change, "batch") == batch,
            "verdict" => change["id"] == verdict.as_str(),
            "comment" => of(change, "review") == id,
            "look" => of(change, "image") == &image,
            kind => panic!("a kind lightbox has none of: {kind}"),
        })
        .collect();
    let named: Vec<(&str, &str)> = changes
        .iter()
        .map(|change| {
            (
                change["kind"].as_str().unwrap(),
                change["id"].as_str().unwrap(),
            )
        })
        .collect();
    let (review_id, comment_id) = (id.to_string(), comment.to_string());
    let expected = [
        ("batch", batch_id.as_str()),
        ("version", version_id.as_str()),
        ("review", review_id.as_str()),
        ("verdict", verdict.as_str()),
        ("comment", comment_id.as_str()),
        ("review", review_id.as_str()),
        ("comment", comment_id.as_str()),
        ("review", review_id.as_str()),
        ("comment", comment_id.as_str()),
    ];
    assert_eq!(named, expected, "{changes:#?}");
    let pair = |at: usize, field: &str| {
        let change = &changes[at];
        (change["from"][field].clone(), change["to"][field].clone())
    };
    let created: Vec<_> = changes[..5].iter().map(|c| c["from"].is_null()).collect();
    assert_eq!(created, [true; 5], "each made by its write");
    assert_eq!(
        pair(0, "project"),
        (serde_json::Value::Null, project.as_str().into())
    );
    assert_eq!(pair(0, "awaited"), (serde_json::Value::Null, false.into()));
    assert_eq!(
        pair(5, "delivery"),
        ("pending".into(), "undelivered".into())
    );
    assert_eq!(pair(6, "state"), ("unread".into(), "read".into()));
    assert_eq!(pair(7, "summary_state"), ("unread".into(), "read".into()));
    assert_eq!(pair(8, "state"), ("read".into(), "done".into()));
    assert_eq!(pair(8, "note"), (serde_json::Value::Null, "fixed".into()));
    assert!(
        changes
            .iter()
            .all(|c| c["cursor"].is_string() && c["at"].is_i64())
    );
}

#[test]
fn changes_follow_prints_a_batch_s_change_as_its_add_commits_and_the_manual_lists_it() {
    use std::io::BufRead;
    let scratch = Scratch::new("follow");
    let name = unique("follow");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let file = write(&dir, "x.png", &png(3, 3, &name));
    let exported = export(&scratch);
    let cursor = exported["cursor"].as_str().expect("the export's cursor");
    let following = ["changes", "--follow", "--kind", "batch", "--since", cursor];
    let mut follow = binary(&scratch, &following);
    follow
        .stdout(std::process::Stdio::piped())
        .stdin(std::process::Stdio::null());
    let mut child = follow.spawn().expect("it follows");
    let stdout = child.stdout.take().unwrap();
    let (lines, read) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(stdout).lines() {
            if lines.send(line.unwrap()).is_err() {
                return;
            }
        }
    });
    let (added, code) = add(&scratch, &[&file], &[]);
    assert_eq!(code, 0, "{added}");
    let batch = added["batch"].to_string();
    let event = loop {
        let line = read
            .recv_timeout(std::time::Duration::from_secs(30))
            .expect("a line within 30 s");
        let line: serde_json::Value = serde_json::from_str(&line).expect("a JSON line");
        let event = line["event"].clone();
        assert_eq!(event["kind"], "batch", "{line}");
        if event["id"] == batch.as_str() {
            break event;
        }
    };
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(event["from"], serde_json::Value::Null, "{event}");
    assert_eq!(event["to"]["id"], added["batch"], "{event}");

    let help = Command::new(BINARY).arg("--help").output().unwrap();
    let help = String::from_utf8(help.stdout).unwrap();
    assert!(help.contains("- `lightbox changes`: "), "{help}");
}

#[test]
fn doctor_answers_its_findings_each_table_and_the_bytes_the_blobs_take() {
    let scratch = Scratch::new("bytes");
    let name = unique("bytes");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let bytes = |answer: &serde_json::Value| answer["store"]["blob_bytes"].as_u64().unwrap();
    let (answer, code) = run(binary(&scratch, &["doctor"]));
    assert_eq!((&answer["findings"], code), (&serde_json::json!([]), 0));
    let tables = answer["store"]["tables"]
        .as_object()
        .expect("rows per table");
    let mut names: Vec<&str> = tables.keys().map(String::as_str).collect();
    names.sort_unstable();
    let expected = [
        "batch_images",
        "batches",
        "comments",
        "images",
        "looks",
        "projects",
        "reviews",
        "settings",
        "text_verdicts",
        "texts",
        "verdicts",
        "versions",
    ];
    assert_eq!(names, expected, "{answer}");
    let before = bytes(&answer);
    let (one, two) = (
        png(3, 3, &format!("{name}-1")),
        png(3, 3, &format!("{name}-22")),
    );
    let a = write(&dir, "a.png", &one);
    // The same content twice is stored once.
    let same = write(&dir, "same.png", &one);
    let b = write(&dir, "b.png", &two);
    let (answer, code) = add(&scratch, &[&a, &same, &b], &[]);
    assert_eq!(code, 0, "{answer}");
    let (doctor, code) = run(binary(&scratch, &["doctor"]));
    assert_eq!(code, 0, "{doctor}");
    let added = (one.len() + two.len()) as u64;
    // A server's store holds every test's blobs: it grew by at least ours.
    assert!(bytes(&doctor) >= before + added, "{doctor}");
    if scratch.blobs().is_some() {
        assert_eq!(bytes(&doctor), added, "{doctor}");
        assert_eq!(doctor["store"]["tables"]["versions"], 3, "{doctor}");
        assert_eq!(doctor["store"]["blobs"], 2, "{doctor}");
    }
}

#[test]
fn files_outside_a_repo_or_in_a_repo_without_origin_are_refused_each_named() {
    let scratch = Scratch::new("refused");
    let name = unique("refused");
    let loose = write(&scratch.0.join("loose"), "loose.png", &png(1, 1, &name));
    let bare = repo(&scratch, "bare", None);
    let orphan = write(&bare, "orphan.png", &png(1, 1, &format!("{name}-o")));
    let (answer, code) = add(&scratch, &[&loose, &orphan], &[]);
    assert_eq!(code, 1, "{answer}");
    let faults = answer["faults"].as_array().expect("its faults");
    let fault = |code: &str| {
        let fault = faults.iter().find(|fault| fault["code"] == code);
        fault.unwrap_or_else(|| panic!("no {code} in {answer}"))
    };
    let (outside, no_origin) = (fault("not_in_repo"), fault("no_origin"));
    let named = |fault: &serde_json::Value, file: &Path| {
        let message = fault["message"].as_str().unwrap();
        assert!(message.contains(file.to_str().unwrap()), "{fault}");
        assert!(!fault["fix"].as_str().unwrap().is_empty(), "{fault}");
    };
    named(outside, &loose);
    named(no_origin, &orphan);
    let fix = format!("git -C '{}' remote add origin <url>", bare.display());
    assert_eq!(no_origin["fix"], fix.as_str(), "{no_origin}");
    let projects = rows(&export(&scratch), "projects").clone();
    assert!(
        !projects
            .iter()
            .any(|row| row["origin"].as_str().unwrap().contains(&name))
    );
    // Asked from there, what reads a project is refused so too.
    let refused_in = |dir: &Path| {
        let mut command = binary(&scratch, &["alignment"]);
        command.current_dir(dir);
        let (answer, code) = run(command);
        let fault = &answer["faults"][0];
        assert_eq!((&fault["code"], code), (&"no_origin".into(), 1), "{answer}");
        (fault["message"].clone(), fault["fix"].clone())
    };
    let root = bare.display();
    let message = format!(". is in the repo {root}, which has no remote origin");
    assert_eq!(refused_in(&bare), (message.into(), fix.into()));
    // An origin that names no project is none, the repo named for it.
    let nameless = repo(&scratch, "nameless", Some("/"));
    let root = nameless.display();
    let message = format!("{root} is in the repo {root}, which has no remote origin");
    let fix = format!("git -C '{root}' remote add origin <url>");
    assert_eq!(refused_in(&nameless), (message.into(), fix.into()));
}

#[cfg(unix)]
#[test]
fn a_path_not_there_not_an_image_or_not_readable_is_refused_naming_it() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new("paths");
    let name = unique("paths");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let shut = |path: &Path, mode: u32| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    let gone = dir.join("gone.png");
    let notes = write(&dir, "notes.txt", b"words");
    let closed = dir.join("closed");
    write(&closed, "a.png", &png(1, 1, &name));
    shut(&closed, 0o000);
    let (answer, code) = add(&scratch, &[&gone, &notes, &closed], &[]);
    // Opened again, so the scratch directory can be removed.
    shut(&closed, 0o755);
    assert_eq!(code, 1, "{answer}");
    let faults = answer["faults"].as_array().expect("its faults").iter();
    let messages: Vec<&str> = (faults.clone())
        .map(|fault| fault["message"].as_str().unwrap())
        .collect();
    let not_there = |path: &Path| format!("{} is not there", path.display());
    let no_image = "is not an image (png, jpg, jpeg, webp, gif)";
    assert_eq!(
        messages,
        [
            not_there(&gone),
            format!("{} {no_image}", notes.display()),
            not_there(&closed)
        ]
    );
    for fault in faults {
        let fix = "give `lightbox add` image files, or directories that hold them";
        assert_eq!(fault["fix"], fix, "{fault}");
    }

    let secret = write(&dir, "secret.png", &png(1, 1, &name));
    shut(&secret, 0o000);
    let (answer, code) = add(&scratch, &[&secret], &[]);
    assert_eq!(code, 1, "{answer}");
    let error = answer["error"].as_str().expect("its error");
    assert!(error.contains(secret.to_str().unwrap()), "{answer}");
    assert!(error.contains("Permission denied"), "{answer}");
}

/// Only a build with `serve` or `remote` has the HTTP API: `gate.sh` runs it
/// from both.
#[cfg(any(feature = "serve", feature = "remote"))]
#[test]
fn help_openapi_has_each_path_help_api_lists_and_no_other() {
    let api = Command::new(BINARY).args(["help", "api"]).output().unwrap();
    let api = String::from_utf8(api.stdout).unwrap();
    let mut listed: Vec<&str> = api
        .lines()
        .filter_map(|line| line.strip_prefix("- `POST "))
        .filter_map(|line| line.split('`').next())
        .collect();
    listed.sort_unstable();
    let mut openapi = Command::new(BINARY);
    openapi.args(["help", "openapi"]);
    let (openapi, code) = run(openapi);
    let paths = openapi["paths"].as_object().expect("its paths");
    let paths: Vec<&str> = paths.keys().map(String::as_str).collect();
    assert_eq!((paths, code), (listed, 0));
    assert_eq!(openapi["openapi"], "3.1.0");
    let schemas = &openapi["components"]["schemas"];
    assert!(schemas["Request"]["oneOf"].is_array());
    assert!(schemas["Answer"]["anyOf"].is_array());
    // A served batch's images are bounded together, not only each one and
    // their count: the bound is the API's, so its OpenAPI says it.
    let together = format!(
        "The body's files are at most {} bytes together.",
        256 * 1024 * 1024
    );
    for path in ["/add", "/review"] {
        let body = &openapi["paths"][path]["post"]["requestBody"]["content"];
        let schema = &body["multipart/form-data"]["schema"];
        assert_eq!(schema["description"], together.as_str(), "{path}");
    }
}

/// `lightbox serve` with `args`, its store the scratch's own whatever
/// `LIGHTBOX_SERVER` says, killed when dropped.
#[cfg(feature = "serve")]
struct Served {
    child: std::process::Child,
    /// Where it says it listens, `http://127.0.0.1:<port>`.
    url: String,
}

#[cfg(feature = "serve")]
impl Served {
    /// Starts it and reads where it listens; or its refusal and exit code.
    fn start(scratch: &Scratch, args: &[&str]) -> Result<Served, (serde_json::Value, i32)> {
        Served::spawn(binary(scratch, &[&["serve"][..], args].concat()))
    }

    /// Starts `command`, a `serve`, and reads where it listens.
    fn spawn(mut command: Command) -> Result<Served, (serde_json::Value, i32)> {
        use std::io::BufRead;
        command
            .env_remove(SERVER)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null());
        let mut child = command.spawn().expect("serve starts");
        let mut line = String::new();
        let stdout = child.stdout.take().unwrap();
        std::io::BufReader::new(stdout)
            .read_line(&mut line)
            .unwrap();
        let said: serde_json::Value = serde_json::from_str(&line).expect("one JSON line");
        match said["serving"].as_str() {
            Some(url) => Ok(Served {
                url: url.to_owned(),
                child,
            }),
            None => {
                let code = child.wait().unwrap().code().expect("it exits");
                Err((said, code))
            }
        }
    }

    /// `method path` with `body`: the status, the content type and the body.
    fn call(&self, method: &str, path: &str, body: &str) -> (u16, String, Vec<u8>) {
        self.call_with(method, path, "", body)
    }

    /// `method path` with `body`, `headers` besides, each a line ending in
    /// CRLF: the status, the content type and the body.
    fn call_with(
        &self,
        method: &str,
        path: &str,
        headers: &str,
        body: &str,
    ) -> (u16, String, Vec<u8>) {
        let (head, body) = self.raw(method, path, headers, body);
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        (status, header(&head, "content-type"), body)
    }

    /// As [`Served::call_with`]: the answer's whole head, and its body.
    fn raw(&self, method: &str, path: &str, headers: &str, body: &str) -> (String, Vec<u8>) {
        use std::io::{Read, Write};
        let address = self.url.trim_start_matches("http://");
        let mut stream = std::net::TcpStream::connect(address).expect("it answers");
        let request = format!(
            "{method} {path} HTTP/1.0\r\nHost: {address}\r\nContent-Type: application/json\r\n{headers}Content-Length: {}\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        let end = answer
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("a head");
        let head = String::from_utf8_lossy(&answer[..end]).into_owned();
        (head, answer[end + 4..].to_vec())
    }

    /// Each `(method, path, body)` of `requests` sent on one kept
    /// connection, as HTTP/1.1, one after the other: each status and body.
    fn kept(&self, requests: &[(&str, String, String)]) -> Vec<(u16, Vec<u8>)> {
        use std::io::{BufRead, BufReader, Read, Write};
        let address = self.url.trim_start_matches("http://");
        let stream = std::net::TcpStream::connect(address).expect("it answers");
        let mut writer = stream.try_clone().unwrap();
        let mut reader = BufReader::new(stream);
        let mut answers = Vec::new();
        for (method, path, body) in requests {
            let request = format!(
                "{method} {path} HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            writer.write_all(request.as_bytes()).unwrap();
            let mut status = String::new();
            reader.read_line(&mut status).unwrap();
            let status = status.split(' ').nth(1).expect("a status").parse().unwrap();
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line.trim().is_empty() {
                    break;
                }
                if let Some((name, value)) = line.split_once(':')
                    && name.eq_ignore_ascii_case("content-length")
                {
                    length = value.trim().parse().unwrap();
                }
            }
            let mut answer = vec![0; length];
            reader.read_exact(&mut answer).unwrap();
            answers.push((status, answer));
        }
        answers
    }

    /// `GET path`'s body, as text, which must answer 200.
    fn page(&self, path: &str) -> String {
        let (status, _, body) = self.call("GET", path, "");
        let body = String::from_utf8(body).unwrap();
        assert_eq!(status, 200, "GET {path}: {body}");
        body
    }

    /// `GET /api<path>`'s JSON, which must answer 200.
    fn json(&self, path: &str) -> serde_json::Value {
        serde_json::from_str(&self.page(&format!("/api{path}"))).expect("JSON")
    }
}

/// The value of header `name` in an answer's `head`; empty for none.
#[cfg(feature = "serve")]
fn header(head: &str, name: &str) -> String {
    head.lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(named, _)| named.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.trim().to_owned())
        .unwrap_or_default()
}

/// A browser loading a page's thumbnails: several kept connections opened
/// at once, each asking for blobs one after the other while the others
/// stay open; every request answered within a bound, many times over.
#[cfg(feature = "serve")]
#[test]
fn serve_answers_every_blob_on_kept_connections_opened_at_once() {
    use std::io::{BufRead, BufReader, Read, Write};
    let scratch = Scratch::new("thumbnails");
    let name = unique("thumbnails");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let files: Vec<PathBuf> = (0..5)
        .map(|n| {
            write(
                &dir,
                &format!("{n}.png"),
                &png(4, 4, &format!("{name}-{n}")),
            )
        })
        .collect();
    let paths: Vec<&Path> = files.iter().map(PathBuf::as_path).collect();
    // Added to the scratch's own store, the one `Served` serves.
    let mut command = binary(&scratch, &["add"]);
    command.args(&paths).env_remove(SERVER);
    let (added, code) = run(command);
    assert_eq!(code, 0, "{added}");
    let blobs: Vec<String> = added["images"]
        .as_array()
        .unwrap()
        .iter()
        .map(|image| format!("/blobs/{}", image["sha256"].as_str().unwrap()))
        .collect();
    // The status of `GET path` of `address` on `reader`'s connection, its
    // body read; none if it is not answered within the bound.
    let get = |address: &str,
               writer: &mut std::net::TcpStream,
               reader: &mut BufReader<std::net::TcpStream>,
               path: &str|
     -> Option<u16> {
        let request = format!("GET {path} HTTP/1.1\r\nHost: {address}\r\n\r\n");
        writer.write_all(request.as_bytes()).ok()?;
        let mut status = String::new();
        reader.read_line(&mut status).ok()?;
        let status = status.split(' ').nth(1)?.parse().ok()?;
        let mut length = 0;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).ok()?;
            if line.trim().is_empty() {
                break;
            }
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                length = value.trim().parse().ok()?;
            }
        }
        reader.read_exact(&mut vec![0; length]).ok()?;
        Some(status)
    };
    // A burst on a server just started, its connections more than the
    // workers it starts with, each time.
    let (connections, rounds) = (16, 4);
    for round in 0..rounds {
        let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");
        let address = served.url.trim_start_matches("http://");
        let open = std::sync::Barrier::new(connections);
        let done = std::sync::Barrier::new(connections);
        let statuses: Vec<Vec<Option<u16>>> = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..connections)
                .map(|n| {
                    let (open, done, blobs, get) = (&open, &done, &blobs, &get);
                    scope.spawn(move || {
                        let stream = std::net::TcpStream::connect(address).expect("it answers");
                        stream
                            .set_read_timeout(Some(std::time::Duration::from_secs(3)))
                            .unwrap();
                        // Each first request sent at once, as a page asks.
                        open.wait();
                        let mut writer = stream.try_clone().unwrap();
                        let mut reader = BufReader::new(stream);
                        let statuses = (0..3)
                            .map(|k| {
                                get(
                                    address,
                                    &mut writer,
                                    &mut reader,
                                    &blobs[(n + k) % blobs.len()],
                                )
                            })
                            .collect();
                        // Kept open until every connection is through, as a
                        // browser keeps them.
                        done.wait();
                        statuses
                    })
                })
                .collect();
            threads.into_iter().map(|t| t.join().unwrap()).collect()
        });
        let unanswered = statuses.iter().flatten().filter(|s| s.is_none()).count();
        assert_eq!(unanswered, 0, "round {round}: {statuses:?}");
        assert!(
            statuses.iter().flatten().all(|s| *s == Some(200)),
            "{statuses:?}"
        );
    }
}

/// The heads that end a connection: one that asks to close is answered,
/// then closed, past 1 KiB of headers as well; one with a chunked body is
/// closed unanswered.
#[cfg(feature = "serve")]
#[test]
fn serve_closes_a_connection_asked_to_and_one_with_a_chunked_body_unanswered() {
    use std::io::{Read, Write};
    let scratch = Scratch::new("heads");
    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");
    let address = served.url.trim_start_matches("http://");
    // All the server sends for `request` on an HTTP/1.1 connection of its
    // own, up to its close; none if it is still open after 5 s.
    let sent = |request: &str| -> Option<String> {
        let mut stream = std::net::TcpStream::connect(address).expect("it answers");
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).ok()?;
        Some(String::from_utf8_lossy(&answer).into_owned())
    };
    let missing = "/api/?batch=999999999";
    for padding in [0, 2 * 1024] {
        let request = format!(
            "GET {missing} HTTP/1.1\r\nHost: {address}\r\nX-Padding: {}\r\nConnection: close\r\n\r\n",
            "x".repeat(padding)
        );
        let answer = sent(&request).expect("closed once answered");
        assert!(answer.starts_with("HTTP/1.1 404 "), "{padding}: {answer}");
        assert!(answer.contains("Connection: close\r\n"), "{answer}");
    }
    let chunked = format!(
        "POST /api/submit HTTP/1.1\r\nHost: {address}\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n0\r\n\r\n"
    );
    assert_eq!(sent(&chunked).as_deref(), Some(""));
}

#[cfg(feature = "serve")]
impl Drop for Served {
    /// Sent SIGTERM, it drains and exits as it would under launchd, so
    /// what it ran is recorded (an instrumented build writes its profile
    /// at exit); killed only if it has not gone within its drain.
    fn drop(&mut self) {
        let pid = self.child.id().to_string();
        let _ = Command::new("kill").args(["-TERM", &pid]).status();
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_secs(25) {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A command whose body comes well after its head, as a loaded host or a
/// client that writes the two apart sends it, is answered from that body,
/// never as an empty one; so is a second command sent on
/// the same connection after a pause. A page whose first line comes as
/// late, and in parts, is answered as the page.
#[cfg(feature = "serve")]
#[test]
fn serve_reads_a_command_s_body_that_arrives_after_its_head() {
    use std::io::{BufRead, BufReader, Read, Write};
    let scratch = Scratch::new("late-body");
    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");
    let address = served.url.trim_start_matches("http://");
    let stream = std::net::TcpStream::connect(address).expect("it answers");
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(10)))
        .unwrap();
    let mut writer = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);
    // Beside it a page's request, silent through the first pause below, its
    // first line then sent in two parts with the second pause between.
    let mut paged = std::net::TcpStream::connect(address).expect("it answers");
    paged
        .set_read_timeout(Some(std::time::Duration::from_secs(10)))
        .unwrap();
    let line = format!("GET / HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n");
    let parts = line.split_at(2);
    let body = r#"{"command":"doctor"}"#;
    for (round, part) in [parts.0, parts.1].into_iter().enumerate() {
        let head = format!(
            "POST /doctor HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        writer.write_all(head.as_bytes()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        paged.write_all(part.as_bytes()).unwrap();
        writer.write_all(body.as_bytes()).unwrap();
        let mut status = String::new();
        reader.read_line(&mut status).unwrap();
        let mut length = 0;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                length = value.trim().parse().unwrap();
            }
        }
        let mut answer = vec![0; length];
        reader.read_exact(&mut answer).unwrap();
        let answer = String::from_utf8_lossy(&answer);
        assert!(
            status.starts_with("HTTP/1.1 200 "),
            "{round}: {status}{answer}"
        );
        // A pause between commands, as between two a client sends on one
        // kept connection.
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    let mut page = String::new();
    paged.read_to_string(&mut page).unwrap();
    assert!(page.starts_with("HTTP/1.1 200 "), "{page}");
    assert!(page.contains("Content-Type: text/html"), "{page}");
}

#[cfg(feature = "serve")]
#[test]
fn serve_answers_the_desk_as_a_page_and_as_json_what_it_names_and_no_other_page() {
    let scratch = Scratch::new("browse");
    let name = unique("browse");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let project = format!("example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let local = |paths: &[&Path]| {
        let mut command = binary(&scratch, &["add"]);
        command.args(paths).env_remove(SERVER);
        let (answer, code) = run(command);
        assert_eq!(code, 0, "{answer}");
        answer
    };
    write(&dir, "shots/a.png", &png(4, 4, &format!("{name}-a")));
    write(&dir, "shots/b.png", &png(4, 4, &format!("{name}-b")));
    write(&dir, "c.png", &png(4, 4, &format!("{name}-c")));
    let first = local(&[&dir]);
    let changed = png(4, 4, &format!("{name}-a2"));
    write(&dir, "shots/a.png", &changed);
    let second = local(&[&dir]);
    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");

    // What the batch changed alone, each beside the version it was measured
    // against; with no manifest and no flow file, by directory.
    let narrow = served.json(&format!("/?batch={}", second["batch"]))["open"].clone();
    let keys = |open: &serde_json::Value| -> Vec<String> {
        let cards = open["cards"].as_array().unwrap().iter();
        cards
            .map(|card| card["key"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(keys(&narrow), ["directory:shots"], "{narrow}");
    assert_eq!(narrow["batch"]["unchanged"], 2, "{narrow}");
    let shown = &pictures(&narrow)[0];
    assert_eq!(
        (&shown["path"], &shown["outcome"], &shown["version"]["seq"]),
        (&"shots/a.png".into(), &"changed".into(), &2.into())
    );
    assert_eq!(shown["baseline"]["seq"], 1, "the previous version");
    let all = batch_on(&served, &second["batch"]);
    assert_eq!(
        keys(&all),
        ["directory:(the repo's root)", "directory:shots"]
    );
    let new = batch_on(&served, &first["batch"]);
    let new = pictures(&new);
    assert_eq!(new.len(), 3, "{new:?}");
    for one in &new {
        assert_eq!(one["outcome"], "new", "{one}");
        assert!(one["baseline"].is_null(), "the first version has none");
    }

    // The page draws the same view, which it holds as JSON for its script,
    // and where that lays the receipt of what is submitted.
    let sha = shown["version"]["sha256"].as_str().unwrap();
    let html = served.page(&format!("/?batch={}", second["batch"]));
    assert!(html.contains(sha) && !html.contains("shots/b.png"));
    assert!(
        html.contains("2 pictures it did not change left out"),
        "{html}"
    );
    assert!(html.contains("<dialog class=receipts "), "{html}");
    let whole = served.page("/?project=first");
    let (_, short) = project.rsplit_once('/').unwrap();
    let title = format!("<title>{short} · lightbox</title>");
    assert!(whole.contains(&title), "{whole}");
    assert!(whole.contains(&format!("title=\"{project}\"")), "{whole}");

    // The desk is the only page: where another was, nothing is.
    let image = &shown["image"];
    for path in [
        String::from("/projects"),
        format!("/projects/{}", narrow["project"]),
        format!("/projects/{}/flows", narrow["project"]),
        format!("/projects/{}/deleted", narrow["project"]),
        format!("/projects/{}/inbox", narrow["project"]),
        format!("/batches/{}", second["batch"]),
        format!("/images/{image}"),
        format!("/images/{image}/versions/2"),
        String::from("/reviews/1"),
    ] {
        assert_eq!(served.call("GET", &path, "").0, 404, "{path}");
        // What the desk itself reads of these is answered as JSON still.
        if !path.ends_with("/deleted") {
            let path = format!("/api{path}");
            assert_eq!(served.call("GET", &path, "").0, 404, "{path}");
        }
    }

    let (status, content_type, bytes) = served.call("GET", &format!("/blobs/{sha}"), "");
    assert_eq!((status, content_type.as_str()), (200, "image/png"));
    assert_eq!(bytes, changed);
    let (status, _, _) = served.call("GET", &format!("/blobs/{}", "0".repeat(64)), "");
    assert_eq!(status, 404);
    // What the page loads, each as what it is; a page is only read, and a
    // page's post runs only the commands a page has.
    for (path, media) in [
        ("/page.css", "text/css; charset=utf-8"),
        ("/page.js", "text/javascript; charset=utf-8"),
        ("/desk.js", "text/javascript; charset=utf-8"),
        ("/places.js", "text/javascript; charset=utf-8"),
    ] {
        let (status, content_type, body) = served.call("GET", path, "");
        assert_eq!((status, content_type.as_str()), (200, media), "{path}");
        assert!(!body.is_empty(), "{path}");
        let (status, _, body) = served.call("HEAD", path, "");
        assert_eq!((status, body.len()), (200, 0), "HEAD {path}");
    }
    for (body, why) in [
        (r#"{"command":"doctor"}"#, "only `submit`, `deliver`"),
        ("{", "the body is not a page's Request"),
    ] {
        let (status, _, answer) = served.call("POST", "/api/submit", body);
        let answer: serde_json::Value = serde_json::from_slice(&answer).unwrap();
        assert_eq!(
            (status, &answer["faults"][0]["code"]),
            (400, &"usage".into())
        );
        assert!(
            answer["error"].as_str().unwrap().starts_with(why),
            "{answer}"
        );
    }
    // The commands are served on the same port.
    let (status, _, body) = served.call("POST", "/doctor", r#"{"command":"doctor"}"#);
    let doctor: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!((status, &doctor["findings"]), (200, &serde_json::json!([])));
}

/// Writes a manifest at `dir/lightbox.json` naming each of `images`,
/// `(path, screen, state, language)`.
fn manifest(dir: &Path, images: &[(String, &str, &str, &str)]) {
    let images: serde_json::Map<String, serde_json::Value> = images
        .iter()
        .map(|(path, screen, state, language)| {
            let shot = serde_json::json!({
                "screen": screen, "state": state, "variants": {"language": language, "appearance": "light"}
            });
            (path.clone(), shot)
        })
        .collect();
    let manifest = serde_json::json!({"kind": "lightbox.manifest", "version": 1, "images": images});
    write(dir, "lightbox.json", manifest.to_string().as_bytes());
}

#[cfg(feature = "serve")]
#[test]
fn a_batch_with_a_manifest_is_grouped_by_screen_then_state_one_variant_shown_each_picture_at_its_scale()
 {
    let scratch = Scratch::new("screens");
    let name = unique("screens");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let local = |paths: &[&Path]| {
        let mut command = binary(&scratch, &["add"]);
        command.args(paths).env_remove(SERVER);
        let (answer, code) = run(command);
        assert_eq!(code, 0, "{answer}");
        answer
    };
    // An earlier batch rendered two pictures in `zh`: the variant the
    // project uses most.
    let earlier = dir.join("earlier");
    let mut named = Vec::new();
    for state in ["a", "b"] {
        let path = format!("zh/home-{state}.png");
        write(
            &earlier,
            &path,
            &png(4, 4, &format!("{name}-earlier-{state}")),
        );
        named.push((path, "home", state, "zh"));
    }
    manifest(&earlier, &named);
    local(&[&earlier]);
    // 2 screens × 2 states × 3 variants, the language a directory of each.
    let out = dir.join("out");
    let mut named = Vec::new();
    for screen in ["people", "photo"] {
        for state in ["empty", "failed"] {
            for language in ["ar", "en", "zh"] {
                let path = format!("{language}/{screen}-{state}.png");
                let salt = format!("{name}-{screen}-{state}-{language}");
                write(&out, &path, &png(4, 4, &salt));
                named.push((path, screen, state, language));
            }
        }
    }
    manifest(&out, &named);
    // One picture no manifest names stays by its directory.
    write(
        &out,
        "loose/other.png",
        &png(4, 4, &format!("{name}-loose")),
    );
    let first = local(&[&out]);
    let again = local(&[&out]);
    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");

    // A card for each screen, then one for the directory; a screen's states
    // by name, each told by the variant the project uses most: `zh`, 6 of
    // its images, the others 4.
    let page = batch_on(&served, &first["batch"]);
    let cards = page["cards"].as_array().unwrap();
    let keys: Vec<&str> = (cards.iter())
        .map(|card| card["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        keys,
        ["screen:people", "screen:photo", "directory:out/loose"],
        "{page}"
    );
    for card in &cards[..2] {
        let steps = card["steps"].as_array().unwrap();
        let names: Vec<&str> = (steps.iter())
            .map(|step| step["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["Empty", "Failed"], "{card}");
        for step in steps {
            let drawn = step["states"][0]["pictures"].as_array().unwrap();
            let variants: Vec<&str> = (drawn.iter())
                .map(|one| one["variant"].as_str().unwrap())
                .collect();
            assert_eq!(variants, ["zh", "ar", "en"], "{step}");
            assert!(drawn.iter().all(|one| one["outcome"] == "new"), "{step}");
        }
    }

    // Added again unchanged, nothing is shown until it is asked for.
    let unchanged = served.json(&format!("/?batch={}", again["batch"]))["open"].clone();
    assert_eq!(unchanged["cards"], serde_json::json!([]), "{unchanged}");
    assert_eq!(unchanged["batch"]["unchanged"], 13, "{unchanged}");
    let all = pictures(&batch_on(&served, &again["batch"]));
    assert_eq!(all.len(), 13);
    assert!(all.iter().all(|one| one["outcome"] == "unchanged"));

    // One picture of a state changed: that one alone, and beside it one
    // asked for by its image, though the batch did not change it.
    let path = "ar/people-empty.png";
    write(&out, path, &png(4, 4, &format!("{name}-{path}-again")));
    let mixed = local(&[&out]);
    let at = |query: &str| {
        let open = &served.json(&format!("/?batch={}{query}", mixed["batch"]))["open"];
        let mut paths: Vec<String> = (pictures(open).iter())
            .map(|one| one["path"].as_str().unwrap().to_owned())
            .collect();
        paths.sort();
        paths
    };
    let changed = String::from("out/ar/people-empty.png");
    assert_eq!(at(""), std::slice::from_ref(&changed));
    let other = all
        .iter()
        .find(|one| one["path"] == "out/en/photo-failed.png");
    let other = format!("&image={}", other.unwrap()["image"]);
    assert_eq!(
        at(&other),
        [changed, String::from("out/en/photo-failed.png")]
    );

    // A picture keeps the scale its manifest renders it at, 1 when it names
    // none.
    let scaled = dir.join("scaled");
    write(&scaled, "page.png", &png(4, 4, &format!("{name}-page")));
    write(&scaled, "phone.png", &png(6, 9, &format!("{name}-phone")));
    let manifest = serde_json::json!({"kind": "lightbox.manifest", "version": 1, "images": {
        "page.png": {"screen": "home", "state": "page"},
        "phone.png": {"screen": "home", "state": "phone", "scale": 3},
    }});
    write(&scaled, "lightbox.json", manifest.to_string().as_bytes());
    let page = batch_on(&served, &local(&[&scaled])["batch"]);
    let mut scales: Vec<(String, i64)> = (pictures(&page).iter())
        .map(|one| {
            let path = one["path"].as_str().unwrap().to_owned();
            (path, one["version"]["scale"].as_i64().unwrap())
        })
        .collect();
    scales.sort();
    let expected = [("scaled/page.png", 1), ("scaled/phone.png", 3)];
    assert_eq!(
        scales,
        expected.map(|(path, scale)| (path.to_owned(), scale)),
        "{page}"
    );
}

#[cfg(feature = "serve")]
#[test]
fn two_variant_sets_at_one_path_are_a_clash_not_a_change_shown_apart_and_named_by_doctor() {
    let scratch = Scratch::new("clash");
    let name = unique("clash");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let out = dir.join("out");
    let path = "out/home-edit.png";
    // Each add on this process's store: doctor reads it whole.
    let local = |device: &str, salt: &str| {
        write(&out, "home-edit.png", &png(4, 4, &format!("{name}-{salt}")));
        let shot =
            serde_json::json!({"screen": "home", "state": "edit", "variants": {"device": device}});
        let manifest = serde_json::json!({"kind": "lightbox.manifest", "version": 1, "images": {"home-edit.png": shot}});
        write(&out, "lightbox.json", manifest.to_string().as_bytes());
        let mut command = binary(&scratch, &["add"]);
        command.arg(&out).env_remove(SERVER);
        let (answer, code) = run(command);
        assert_eq!(code, 0, "{answer}");
        answer
    };
    let first = local("a", "a");
    assert_eq!(outcome(&first, path).0, "new", "{first}");
    let second = local("b", "b");
    let third = local("a", "a");
    for (answer, was, is) in [(&second, "a", "b"), (&third, "b", "a")] {
        let image = &answer["images"][0];
        assert_eq!(image["outcome"], "clash", "{answer}");
        assert_eq!(
            image["clash"],
            serde_json::json!({"against": {"device": was}, "variants": {"device": is}}),
            "{answer}"
        );
    }
    // Rendered again as it was, the same variant set: unchanged, no clash.
    let again = local("a", "a");
    assert_eq!(outcome(&again, path).0, "unchanged", "{again}");
    assert!(again["images"][0].get("clash").is_none(), "{again}");

    // Its batch shows it apart from what it changed, both variant sets
    // named.
    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");
    let page = batch_on(&served, &third["batch"]);
    assert_eq!(page["cards"], serde_json::json!([]), "no change: {page}");
    let clashes = page["clashes"].as_array().expect("its clashes");
    assert_eq!(clashes.len(), 1, "{page}");
    assert_eq!(clashes[0]["path"], path, "{page}");
    assert_eq!(clashes[0]["variants"], serde_json::json!({"device": "a"}));
    assert_eq!(clashes[0]["against"], serde_json::json!({"device": "b"}));
    // An earlier batch's clash is as that batch found it.
    let earlier = batch_on(&served, &second["batch"])["clashes"][0].clone();
    assert_eq!(earlier["variants"], serde_json::json!({"device": "b"}));
    assert_eq!(earlier["version"]["seq"], 2, "{earlier}");

    // The desk lists its project for the clash alone, one row, opening on
    // the pair, both sets named.
    let home = served.json("/");
    let desked = &home["open"];
    let clash = &desked["clashes"][0];
    assert_eq!(
        (&clash["path"], &clash["variant"]),
        (&path.into(), &"a".into())
    );
    assert_eq!(clash["variants"], serde_json::json!({"device": "a"}));
    assert_eq!(clash["against"], serde_json::json!({"device": "b"}));
    assert_eq!(
        (&clash["version"]["seq"], &clash["baseline"]["seq"]),
        (&3.into(), &2.into())
    );
    assert!(clash["since"].is_i64(), "{home}");
    // Never looked at, it counts in no alignment of its project's.
    let inbox = inbox_of(&served)["inbox"].clone();
    assert_eq!(inbox, serde_json::json!([]), "nothing to look at");
    let html = served.page("/?project=first");
    let row = format!(
        "<a class=listed href=\"/?project={}&amp;card=clashes\"><span class=\"told many\">1</span>",
        desked["project"]
    );
    assert!(html.contains(&row), "{row}: {html}");

    // doctor names the path whose recent versions alternate variant sets.
    let checkouts = serde_json::json!([
        {"name": "out", "path": dir, "base": "main", "proving": "proving"},
    ]);
    let tools = format!("{}:/usr/bin:/bin", tracker(&scratch, &checkouts).display());
    let here = |args: &[&str]| {
        let mut command = binary(&scratch, args);
        command.env_remove(SERVER).env("PATH", &tools);
        let (answer, code) = run(command);
        assert_eq!(code, 0, "{answer}");
        answer
    };
    let named = || {
        let doctor = here(&["doctor"]);
        let findings = doctor["findings"].as_array().unwrap();
        assert!(findings.len() <= 1, "{doctor}");
        findings.first().is_some_and(|one| {
            let finding = one["finding"].as_str().unwrap();
            assert!(
                finding.contains(path) && finding.contains("device"),
                "{doctor}"
            );
            true
        })
    };
    // `deleted` marks the batches proving reaches landed; doctor marks none.
    let project = origin.trim_start_matches("https://");
    let land = || {
        let proving = ["update-ref", "refs/remotes/origin/proving", "HEAD"];
        git(&scratch, &dir, &proving);
        here(&["deleted", project]);
    };
    land();
    assert!(named());

    // A later run of its directory lacks it: once that lands it is deleted,
    // and no finding; drawn again, it is one again.
    commit(&scratch, &dir, "no longer drawn");
    std::fs::remove_file(out.join("home-edit.png")).unwrap();
    std::fs::remove_file(out.join("lightbox.json")).unwrap();
    write(&out, "other.png", &png(4, 4, &format!("{name}-other")));
    here(&["add", out.to_str().unwrap()]);
    assert!(named(), "not landed yet");
    land();
    assert!(!named(), "deleted");
    commit(&scratch, &dir, "drawn again");
    local("b", "b");
    land();
    assert!(named(), "drawn again");
}

#[cfg(feature = "serve")]
#[test]
fn a_picture_is_served_at_a_width_asked_for_its_ratio_kept_and_never_enlarged() {
    use image::ImageFormat::{Gif, Jpeg, Png, WebP};
    let scratch = Scratch::new("thumbnails");
    let name = unique("thumbnails");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    // Left half red, right half blue, in each format `add` takes: just wider
    // than the width asked for, so it is scaled down, and no more to decode.
    let drawn = |width: u32, height: u32, format| {
        let halves = image::RgbImage::from_fn(width, height, |x, _| match x * 2 < width {
            true => image::Rgb([255, 0, 0]),
            false => image::Rgb([0, 0, 255]),
        });
        let mut bytes = std::io::Cursor::new(Vec::new());
        halves.write_to(&mut bytes, format).unwrap();
        bytes.into_inner()
    };
    let wide = [
        ("wide.png", Png),
        ("wide.jpg", Jpeg),
        ("wide.webp", WebP),
        ("wide.gif", Gif),
    ];
    for (file, format) in wide {
        write(&dir, file, &drawn(300, 150, format));
    }
    // 16 bits a channel, as a simulator's screenshot: 8 are enough.
    let deep = image::ImageBuffer::from_pixel(300, 150, image::Rgb([65535u16, 0, 0]));
    deep.save(dir.join("deep.png")).unwrap();
    let narrow = drawn(200, 100, Png);
    write(&dir, "narrow.png", &narrow);
    // A PNG by its header alone: no decoder reads it.
    let broken = png(1200, 600, &name);
    write(&dir, "broken.png", &broken);
    let mut command = binary(&scratch, &["add"]);
    command.arg(&dir).env_remove(SERVER);
    let (added, code) = run(command);
    assert_eq!(code, 0, "{added}");
    let sha = |file: &str| {
        let images = added["images"].as_array().unwrap();
        let image = images.iter().find(|image| image["path"] == file).unwrap();
        image["sha256"].as_str().unwrap().to_owned()
    };
    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");
    let at = |sha: &str, width: &str| served.call("GET", &format!("/thumbnails/{sha}/{width}"), "");

    let cache = scratch.0.join("store").join("thumbnails");
    for (file, _) in wide {
        let (status, content_type, bytes) = at(&sha(file), "280");
        assert_eq!(
            (status, content_type.as_str()),
            (200, "image/png"),
            "{file}"
        );
        let scaled = image::load_from_memory(&bytes).unwrap().to_rgb8();
        assert_eq!(scaled.dimensions(), (280, 140), "{file}");
        let (left, right) = (scaled.get_pixel(50, 70), scaled.get_pixel(230, 70));
        assert!(left[0] > 240 && left[2] < 15, "{file}: {left:?}");
        assert!(right[2] > 240 && right[0] < 15, "{file}: {right:?}");
        // Asked for again, and with the cache deleted under it, the same.
        assert_eq!(at(&sha(file), "280").2, bytes, "{file}");
        std::fs::remove_dir_all(&cache).expect("a cache beside the store");
        assert_eq!(at(&sha(file), "280").2, bytes, "{file}");
    }

    let scaled = image::load_from_memory(&at(&sha("deep.png"), "280").2).unwrap();
    assert_eq!(scaled.color(), image::ColorType::Rgb8);
    assert_eq!(scaled.to_rgb8().get_pixel(1, 1).0, [255, 0, 0]);

    // Never enlarged, and one no decoder reads: each served whole.
    assert_eq!(at(&sha("narrow.png"), "280").2, narrow);
    assert_eq!(at(&sha("broken.png"), "280").2, broken);

    // A width outside the set is refused, naming the set.
    for width in ["561", "0", "wide", "99999999999", ""] {
        let (status, _, said) = at(&sha("wide.png"), width);
        let said = String::from_utf8(said).unwrap();
        assert_eq!(status, 400, "{width}: {said}");
        assert!(said.contains("280, 560, 832, 1120"), "{width}: {said}");
    }
    assert_eq!(at(&"0".repeat(64), "560").0, 404);
    assert_eq!(at("..%2Flightbox.db", "560").0, 404);
}

#[cfg(feature = "serve")]
#[test]
fn a_changed_picture_says_how_much_changed_and_outlines_where_beside_the_version_it_was_measured_against()
 {
    let scratch = Scratch::new("differences");
    let name = unique("differences");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let drawn = |width: u32, height: u32, at: &dyn Fn(u32, u32) -> [u8; 3]| {
        let picture = image::RgbImage::from_fn(width, height, |x, y| image::Rgb(at(x, y)));
        let mut bytes = std::io::Cursor::new(Vec::new());
        picture
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        bytes.into_inner()
    };
    let plain = |_, _| [200, 210, 220];
    let add = |scratch: &Scratch| {
        let mut command = binary(scratch, &["add"]);
        command.arg(&dir).env_remove(SERVER);
        let (added, code) = run(command);
        assert_eq!(code, 0, "{added}");
        added["batch"].clone()
    };
    write(&dir, "corner.png", &drawn(100, 50, &plain));
    write(&dir, "faint.png", &drawn(40, 30, &plain));
    write(&dir, "resized.png", &drawn(40, 30, &plain));
    add(&scratch);
    // A 10 by 5 corner, bottom right; one pixel 24 of 255 off, which no
    // eye finds, so no version (ADR 0034); the size turned.
    let corner = |x, y| match x >= 90 && y >= 45 {
        true => [0, 0, 0],
        false => [200, 210, 220],
    };
    write(&dir, "corner.png", &drawn(100, 50, &corner));
    let faint = |x, y| match (x, y) == (7, 9) {
        true => [224, 210, 220],
        false => [200, 210, 220],
    };
    write(&dir, "faint.png", &drawn(40, 30, &faint));
    write(&dir, "resized.png", &drawn(30, 40, &plain));
    write(&dir, "new.png", &drawn(40, 30, &plain));
    let batch = add(&scratch);

    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");
    // Measured apart from the page: shown once, then known.
    let differences = || {
        let images = pictures(&batch_on(&served, &batch));
        let of = |path: &str| {
            let image = images.iter().find(|image| image["path"] == path);
            image.map_or_else(Default::default, |image| {
                (image["said"].clone(), image["outline"].clone())
            })
        };
        ["corner.png", "faint.png", "resized.png", "new.png"].map(of)
    };
    let mut known = differences();
    for _ in 0..100 {
        if !known[0].0.is_null() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        known = differences();
    }
    let area = serde_json::json!({"x": 90, "y": 45, "width": 10, "height": 5});
    assert_eq!(
        known,
        [
            ("1.0% changed".into(), area.clone()),
            // Unchanged, it is not among the batch's changes.
            Default::default(),
            ("Changed size".into(), serde_json::Value::Null),
            Default::default(),
        ]
    );

    // The desk says nothing of how a picture never looked at changed; of one
    // last looked at before, the same, its card told by the change.
    assert!(
        pictures(&served.json("/")["open"])
            .iter()
            .all(|one| one["said"].is_null() && one["outline"].is_null())
    );
    for image in pictures(&batch_on(&served, &batch)) {
        let id = image["image"].to_string();
        let mut look = binary(&scratch, &["look", &id, "--version", "1"]);
        look.env_remove(SERVER);
        assert_eq!(run(look).1, 0);
    }
    // Running CLI `lightbox inbox` on unmeasured pairs never strands `.claim` files.
    let cache = scratch.0.join("store/differences");
    let _ = std::fs::remove_dir_all(&cache);
    let mut inbox_cmd = binary(&scratch, &["inbox"]);
    inbox_cmd.env_remove(SERVER);
    assert_eq!(run(inbox_cmd).1, 0);
    assert!(
        !cache.exists(),
        "CLI inbox must not spawn background diff claims"
    );
    // Let `serve` re-measure via its bounded worker.
    let mut desk = served.json("/");
    for _ in 0..100 {
        let laid = pictures(&desk["open"]);
        if laid
            .iter()
            .find(|one| one["path"] == "corner.png")
            .is_some_and(|one| !one["said"].is_null())
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        desk = served.json("/");
    }
    let card = &desk["open"]["cards"][0];
    let laid = pictures(&desk["open"]);
    let of = |path: &str| {
        let picture = laid.iter().find(|one| one["path"] == path).unwrap();
        (picture["said"].clone(), picture["outline"].clone())
    };
    let null = serde_json::Value::Null;
    assert_eq!(
        ["corner.png", "faint.png", "resized.png", "new.png"].map(of),
        [
            ("1.0% changed".into(), area.clone()),
            // A change no eye sees is none.
            (null.clone(), null.clone()),
            ("Changed size".into(), null.clone()),
            (null.clone(), null),
        ],
        "{desk}"
    );
    assert_eq!(card["telling"]["area"], area, "{card}");

    // Two worktrees draw one picture, each its own: main's change, v3, is
    // beside main's v1, which it was measured against, not other's v2, the
    // latest.
    let other = scratch.0.join("other");
    let other_path = other.to_str().unwrap();
    git(
        &scratch,
        &dir,
        &["worktree", "add", "-q", "-b", "other", other_path],
    );
    commit(&scratch, &dir, "main's");
    commit(&scratch, &other, "other's");
    let drawn_in = |dir: &Path, salt: &str| {
        let file = write(dir, "a.png", &png(4, 4, &format!("{name}-{salt}")));
        let mut command = binary(&scratch, &["add"]);
        command.arg(file).env_remove(SERVER);
        let (answer, code) = run(command);
        assert_eq!(code, 0, "{answer}");
        answer
    };
    drawn_in(&dir, "a");
    drawn_in(&other, "b");
    commit(&scratch, &dir, "main's change");
    let changed = drawn_in(&dir, "a2");
    assert_eq!(outcome(&changed, "a.png"), ("changed".to_owned(), 3));
    let shown = pictures(&batch_on(&served, &changed["batch"]));
    assert_eq!(shown[0]["version"]["seq"], 3, "{shown:?}");
    assert_eq!(shown[0]["baseline"]["seq"], 1, "{shown:?}");
}

#[test]
fn a_manifest_add_cannot_read_is_refused_naming_it() {
    let scratch = Scratch::new("manifest");
    let name = unique("manifest");
    let dir = repo(
        &scratch,
        "repo",
        Some(&format!("https://example.test/t/{name}")),
    );
    let out = dir.join("out");
    write(&out, "a.png", &png(4, 4, &format!("{name}-a")));
    // A screen with no name, and a scale below 1.
    for shot in [
        r#"{"screen": "", "state": "s"}"#,
        r#"{"screen": "s", "state": "s", "scale": 0}"#,
    ] {
        let manifest = format!(
            r#"{{"kind": "lightbox.manifest", "version": 1, "images": {{"a.png": {shot}}}}}"#
        );
        write(&out, "lightbox.json", manifest.as_bytes());
        let (answer, code) = add(&scratch, &[&out], &[]);
        assert_eq!(
            (code, &answer["faults"][0]["code"]),
            (1, &"bad_manifest".into()),
            "{shot}: {answer}"
        );
        assert!(
            answer["error"].as_str().unwrap().contains("lightbox.json"),
            "{shot}: {answer}"
        );
    }
    // Two manifests naming one image.
    write(&out, "lightbox.json", br#"{"kind": "lightbox.manifest", "version": 1, "images": {"a.png": {"screen": "s", "state": "s"}}}"#);
    write(&dir, "lightbox.json", br#"{"kind": "lightbox.manifest", "version": 1, "images": {"out/a.png": {"screen": "s", "state": "s"}}}"#);
    let (answer, code) = add(&scratch, &[&out], &[]);
    assert_eq!(
        (code, &answer["faults"][0]["code"]),
        (1, &"bad_manifest".into()),
        "{answer}"
    );
}

#[cfg(feature = "serve")]
#[test]
fn a_flow_file_lays_each_flow_s_steps_in_order_a_gap_marked_and_a_batch_those_it_drew() {
    let scratch = Scratch::new("flows");
    let name = unique("flows");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let local = |paths: &[&Path]| {
        let mut command = binary(&scratch, &["add"]);
        command.args(paths).env_remove(SERVER);
        let (answer, code) = run(command);
        assert_eq!(code, 0, "{answer}");
        answer
    };
    let out = dir.join("out");
    let shots = [
        ("home", "start"),
        ("home", "signed-in"),
        ("people", "list"),
        ("photo", "empty"),
    ];
    let named: Vec<(String, &str, &str, &str)> = shots
        .iter()
        .map(|(screen, state)| (format!("en/{screen}-{state}.png"), *screen, *state, "en"))
        .collect();
    for (path, ..) in &named {
        write(&out, path, &png(4, 4, &format!("{name}-{path}")));
    }
    manifest(&out, &named);
    let step = |name: &str, screen: &str, state: &str| serde_json::json!({"name": name, "description": format!("{name}, in one line"), "screen": screen, "state": state});
    let flows = serde_json::json!({"kind": "lightbox.flows", "version": 1, "flows": [
        {"name": "Sign in", "description": "A person opens the app and signs in",
         "steps": [step("Open", "home", "start"), step("Signed in", "home", "signed-in")]},
        {"name": "Move out", "description": "A tenant gives notice and leaves",
         "steps": [step("Find them", "people", "list"), step("Give notice", "people", "notice")]},
    ]});
    write(&dir, "lightbox.flows.json", flows.to_string().as_bytes());
    local(&[&out]);
    // On `proving`, one step's picture changes, and so does the state no
    // flow has.
    git(&scratch, &dir, &["checkout", "-q", "-b", "proving"]);
    for path in ["en/home-signed-in.png", "en/photo-empty.png"] {
        write(&out, path, &png(4, 4, &format!("{name}-{path}-2")));
    }
    let second = local(&[&out]);
    // A batch of one picture: the other steps are the project's latest.
    let third = local(&[&out.join("en/home-start.png")]);
    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");

    // Each flow's steps in its file's order, the one no test draws among
    // them; then the screen no flow has.
    let whole = served.json("/?project=first")["open"].clone();
    let step = |name: &str, seqs: &[i64]| (name.to_owned(), seqs.to_vec());
    assert_eq!(
        laid(&whole),
        [
            (
                String::from("flow:Sign in"),
                vec![step("Open", &[1]), step("Signed in", &[2])]
            ),
            (
                String::from("flow:Move out"),
                vec![step("Find them", &[1]), step("Give notice", &[])]
            ),
            (String::from("screen:photo"), vec![step("Empty", &[2])]),
        ],
        "{whole}"
    );
    let sign_in = &whole["cards"][0];
    assert_eq!(
        (&sign_in["description"], &sign_in["steps"][1]["description"]),
        (
            &"A person opens the app and signs in".into(),
            &"Signed in, in one line".into()
        )
    );
    assert_eq!(whole["cards"][1]["steps"][1]["gap"], true, "{whole}");

    // A batch's has the steps it drew alone, the changed first asked for.
    let narrow = served.json(&format!("/?batch={}", second["batch"]))["open"].clone();
    assert_eq!(
        laid(&narrow),
        [
            (String::from("flow:Sign in"), vec![step("Signed in", &[2])]),
            (String::from("screen:photo"), vec![step("Empty", &[2])]),
        ],
        "{narrow}"
    );
    assert_eq!(
        laid(&batch_on(&served, &third["batch"])),
        [(String::from("flow:Sign in"), vec![step("Open", &[1])])]
    );
}

/// Steps as a test reads them: each its name and the version of every picture
/// of it.
#[cfg(feature = "serve")]
type StepsRead = Vec<(String, Vec<i64>)>;

/// The cards of a project as the desk lays it (`desked`): each by its key,
/// with its steps.
#[cfg(feature = "serve")]
fn laid(desked: &serde_json::Value) -> Vec<(String, StepsRead)> {
    let said = |value: &serde_json::Value| value.as_str().unwrap().to_owned();
    let many = |value: &serde_json::Value| value.as_array().cloned().unwrap_or_default();
    (many(&desked["cards"]).iter())
        .map(|card| {
            let steps = many(&card["steps"]).into_iter().map(|step| {
                let drawn = (many(&step["states"]).iter())
                    .flat_map(|state| many(&state["pictures"]))
                    .map(|one| one["version"]["seq"].as_i64().unwrap())
                    .collect();
                (said(&step["name"]), drawn)
            });
            (said(&card["key"]), steps.collect())
        })
        .collect()
}

#[cfg(feature = "serve")]
#[test]
fn each_step_of_a_flow_shows_the_flow_s_common_variant_first_where_it_has_it() {
    let scratch = Scratch::new("common");
    let name = unique("common");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let local = |paths: &[&Path]| {
        let mut command = binary(&scratch, &["add"]);
        command.args(paths).env_remove(SERVER);
        let (answer, code) = run(command);
        assert_eq!(code, 0, "{answer}");
        answer
    };
    // An earlier batch rendered five pictures in `zh`: the variant the
    // project uses most, not the one the flow below has most.
    let earlier = dir.join("earlier");
    let mut named = Vec::new();
    for state in ["a", "b", "c", "d", "e"] {
        let path = format!("zh/home-{state}.png");
        write(&earlier, &path, &png(4, 4, &format!("{name}-{state}")));
        named.push((path, "home", state, "zh"));
    }
    manifest(&earlier, &named);
    local(&[&earlier]);
    // The flow's steps: the first in `en` and `zh`, the next two in `en`
    // alone, the last in `zh` alone; `en` is the flow's common variant.
    let out = dir.join("out");
    let shots = [
        ("start", &["en", "zh"][..]),
        ("list", &["en"][..]),
        ("detail", &["en"][..]),
        ("done", &["zh"][..]),
    ];
    let mut named = Vec::new();
    for (state, languages) in shots {
        for language in languages {
            let path = format!("{language}/app-{state}.png");
            write(&out, &path, &png(4, 4, &format!("{name}-{path}")));
            named.push((path, "app", state, *language));
        }
    }
    manifest(&out, &named);
    let steps: Vec<serde_json::Value> = shots
        .iter()
        .map(|(state, _)| serde_json::json!({"name": state, "description": "In one line.", "screen": "app", "state": state}))
        .collect();
    let flows = serde_json::json!({"kind": "lightbox.flows", "version": 1, "flows": [
        {"name": "Use it", "description": "A person goes through the app", "steps": steps},
    ]});
    write(&dir, "lightbox.flows.json", flows.to_string().as_bytes());
    let batch = local(&[&out]);
    // A later batch renders none of the flow's steps: each is the latest.
    write(
        &earlier,
        "zh/home-a.png",
        &png(4, 4, &format!("{name}-a-2")),
    );
    local(&[&earlier.join("zh/home-a.png")]);
    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");

    let project = served.json("/")["open"]["project"].clone();
    for open in [
        batch_on(&served, &batch["batch"]),
        desked(&served, &project),
    ] {
        let flow = &open["cards"][0];
        assert_eq!(flow["key"], "flow:Use it", "{open}");
        let first: Vec<&serde_json::Value> = (flow["steps"].as_array().unwrap().iter())
            .map(|step| &step["states"][0]["pictures"][0]["variant"])
            .collect();
        assert_eq!(first, ["en", "en", "en", "zh"], "{open}");
    }
}

#[test]
fn a_flow_file_add_cannot_read_is_refused_naming_it() {
    let scratch = Scratch::new("badflows");
    let name = unique("badflows");
    let dir = repo(
        &scratch,
        "repo",
        Some(&format!("https://example.test/t/{name}")),
    );
    write(&dir, "a.png", &png(4, 4, &format!("{name}-a")));
    for flows in [
        r#"{"kind": "lightbox.flows", "version": 1, "flows": [{"name": "f", "description": "d", "steps": [{"name": "s", "description": "", "screen": "a", "state": "b"}]}]}"#,
        r#"{"kind": "lightbox.flows", "version": 1, "flows": [{"name": "f", "description": "d", "steps": []}]}"#,
        r#"{"kind": "lightbox.flows", "version": 1, "flows": "#,
    ] {
        write(&dir, "lightbox.flows.json", flows.as_bytes());
        let (answer, code) = add(&scratch, &[&dir], &[]);
        assert_eq!(
            (code, &answer["faults"][0]["code"]),
            (1, &"bad_flows".into()),
            "{answer}"
        );
        assert!(
            answer["error"]
                .as_str()
                .unwrap()
                .contains("lightbox.flows.json"),
            "{answer}"
        );
    }
}

#[test]
fn a_flow_file_s_language_is_a_tag_and_an_excuse_file_lightbox_cannot_read_is_refused() {
    let scratch = Scratch::new("badexcuses");
    let name = unique("badexcuses");
    let origin = format!("https://example.test/t/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    write(&dir, "a.png", &png(4, 4, &format!("{name}-a")));
    let next = || {
        let mut command = binary(&scratch, &["next", "--all"]);
        command.current_dir(&dir);
        run(command)
    };
    let refused = |code: &str| {
        for (answer, exit) in [add(&scratch, &[&dir], &[]), next()] {
            assert_eq!(exit, 1, "{answer}");
            assert_eq!(answer["faults"][0]["code"], code, "{answer}");
        }
    };
    let flows = |language: &str| {
        let flows = format!(
            r#"{{"kind": "lightbox.flows", "version": 1, "language": "{language}", "flows": []}}"#
        );
        write(&dir, "lightbox.flows.json", flows.as_bytes());
    };
    flows("simplified chinese");
    refused("bad_flows");
    flows("zh-Hans");
    for excuses in [
        r#"{"kind": "lightbox.excuses", "version": 2}"#,
        r#"{"kind": "lightbox.excuses", "version": 1, "no_flow": [{"screen": "a", "state": "b", "reason": "c"}]}"#,
        r#"{"kind": "lightbox.excuses", "version": 1, "excused": []}"#,
    ] {
        write(&dir, "lightbox.excuses.json", excuses.as_bytes());
        refused("bad_excuses");
    }
    write(
        &dir,
        "lightbox.excuses.json",
        br#"{"kind": "lightbox.excuses", "version": 1}"#,
    );
    assert_eq!(next().1, 0);
    assert_eq!(add(&scratch, &[&dir], &[]).1, 0);
}

/// The kinds of `gaps`, a list of `add`'s or of `next`'s.
#[cfg(feature = "serve")]
fn kinds(gaps: &serde_json::Value) -> Vec<&str> {
    let all = gaps.as_array().into_iter().flatten();
    all.map(|gap| gap["kind"].as_str().unwrap()).collect()
}

#[cfg(feature = "serve")]
#[test]
fn add_tells_the_gaps_once_its_batch_lands_and_next_those_of_what_landed() {
    let scratch = Scratch::new("gaps");
    let name = unique("gaps");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let checkouts = serde_json::json!([
        {"name": "shots", "path": dir, "base": "main", "proving": "proving"},
    ]);
    let bin = tracker(&scratch, &checkouts);
    let mut serve = binary(&scratch, &["serve", "--port", "0"]);
    serve
        .env_remove(SERVER)
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()));
    let served = Served::spawn(serve).expect("it serves");
    let here = |args: &[&str]| {
        let mut command = binary(&scratch, args);
        command.args(["--server", &served.url]).current_dir(&dir);
        let (answer, code) = run(command);
        assert_eq!(code, 0, "{answer}");
        answer
    };
    let land = || {
        let args = ["update-ref", "refs/remotes/origin/proving", "HEAD"];
        git(&scratch, &dir, &args);
    };
    land();
    // `shots/` as a run leaves it: each of `drawn` a state of its screen, and
    // a picture no manifest names.
    let draw = |drawn: &[(&str, &str)]| {
        let _ = std::fs::remove_dir_all(dir.join("shots"));
        let files = drawn.iter().map(|(screen, state)| {
            let file = format!("{screen}-{state}.png");
            write(&dir, &format!("shots/{file}"), &png(4, 3, &file));
            (file, *screen, *state, "en")
        });
        let files: Vec<_> = files.collect();
        manifest(&dir.join("shots"), &files);
    };
    let flows = |language: &str| {
        let step = |screen: &str, state: &str| serde_json::json!({"name": "s", "description": "d", "screen": screen, "state": state});
        let steps = [step("search", "results"), step("book", "chosen")];
        let flows = serde_json::json!({
            "kind": "lightbox.flows", "version": 1, "language": language,
            "flows": [{"name": "f", "description": "d", "steps": steps}],
        });
        write(&dir, "lightbox.flows.json", flows.to_string().as_bytes());
    };

    draw(&[("search", "results"), ("paywall", "offered")]);
    write(&dir, "shots/loose.png", &png(4, 3, "loose"));
    // Once, by itself: nothing says a test still draws it.
    write(&dir, "once.png", &png(4, 3, "once"));
    assert_eq!(
        kinds(&here(&["add", "once.png"])["gaps"]),
        ["unnamed-pictures", "no-flow-file"]
    );
    flows("en");
    git(&scratch, &dir, &["add", "-A"]);
    commit(&scratch, &dir, "drawn");
    let expected = [
        "unnamed-pictures",
        "screen-in-no-flow",
        "step-without-picture",
    ];
    assert_eq!(
        kinds(&here(&["add", "--dry-run", "shots"])["gaps"]),
        expected
    );
    let added = here(&["add", "shots"]);
    assert_eq!(kinds(&added["gaps"]), expected);
    assert_eq!(
        added["gaps"][0]["of"],
        serde_json::json!({"shots": ["loose.png"]})
    );

    // Nothing landed: each step lacks its picture, and no picture is there to
    // place or name.
    let next = here(&["next", "--all"]);
    assert_eq!(next["project"], added["project"]);
    assert_eq!(kinds(&next["tasks"]), ["step-without-picture"]);
    assert_eq!(next["counts"]["step-without-picture"], 2);
    land();
    let next = here(&["next", "--all"]);
    assert_eq!(kinds(&next["tasks"]), expected);
    assert_eq!(
        next["tasks"][2]["evidence"],
        serde_json::json!({"book": ["chosen"]})
    );
    assert_eq!(kinds(&here(&["next"])["tasks"]), expected[..1]);

    // A run that draws the step and no longer the others closes them all: what
    // the tests no longer draw is no gap. Until it lands `next` keeps them.
    draw(&[("search", "results"), ("book", "chosen")]);
    git(&scratch, &dir, &["add", "-A"]);
    commit(&scratch, &dir, "drawn again");
    assert_eq!(here(&["add", "shots"]).get("gaps"), None);
    assert_eq!(kinds(&here(&["next", "--all"])["tasks"]), expected);
    land();
    assert_eq!(here(&["next", "--all"])["tasks"], serde_json::json!([]));

    // With no language chosen the labels stay in the one the file declares:
    // another host of the repo may have chosen it.
    flows("zh-Hans");
    assert_eq!(here(&["next", "--all"])["tasks"], serde_json::json!([]));
    assert_eq!(here(&["add", "--dry-run", "shots"]).get("gaps"), None);

    // The labels follow the first language the person chose.
    flows("en");
    here(&["languages", "zh", "en"]);
    let wrong = ["label-language"];
    assert_eq!(kinds(&here(&["next", "--all"])["tasks"]), wrong);
    assert_eq!(kinds(&here(&["add", "--dry-run", "shots"])["gaps"]), wrong);
    flows("zh-Hans");
    assert_eq!(here(&["next", "--all"])["tasks"], serde_json::json!([]));
}

/// The example the manual works out whole is one lightbox takes: each file it
/// shows reads, and only the pictures it leaves out are missing.
#[test]
fn the_flows_topic_s_example_is_taken_as_written() {
    let output = Command::new(BINARY)
        .args(["help", "flows"])
        .output()
        .unwrap();
    let help = String::from_utf8(output.stdout).unwrap();
    let scratch = Scratch::new("example");
    let origin = format!("https://example.test/lightbox-tests/{}", unique("example"));
    let dir = repo(&scratch, "repo", Some(&origin));
    let mut written = Vec::new();
    for block in help.split("```json\n").skip(1) {
        let block = block.split("```").next().unwrap();
        let file: serde_json::Value = serde_json::from_str(block).unwrap();
        let name = match file["kind"].as_str().unwrap() {
            "lightbox.manifest" => "lightbox.json".to_owned(),
            kind => format!("{kind}.json"),
        };
        for path in file["images"].as_object().into_iter().flatten() {
            write(&dir, path.0, &png(4, 3, path.0));
        }
        write(&dir, &name, block.as_bytes());
        written.push(name);
    }
    written.sort();
    let names = [
        "lightbox.excuses.json",
        "lightbox.flows.json",
        "lightbox.json",
    ];
    assert_eq!(written, names);
    let (answer, code) = add(&scratch, &[&dir], &[]);
    assert_eq!(code, 0, "{answer}");
    let gaps = answer["gaps"].as_array().unwrap().iter();
    // A server's store is shared: another test may choose its languages. The
    // excuse of a lamp is another product's.
    let gaps: Vec<_> = gaps.filter(|gap| gap["kind"] != "label-language").collect();
    let kinds: Vec<_> = gaps
        .iter()
        .map(|gap| gap["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["step-without-picture", "bad-excuse"], "{answer}");
    assert_eq!(gaps[1]["of"], serde_json::json!({"lamp": ["light"]}));
}

#[test]
fn add_s_help_describes_the_manifest() {
    let output = Command::new(BINARY)
        .args(["add", "--help"])
        .output()
        .unwrap();
    let help = String::from_utf8(output.stdout).unwrap();
    for word in [
        "lightbox.json",
        "\"kind\": \"lightbox.manifest\"",
        "\"screen\"",
        "\"state\"",
        "\"variants\"",
        "bad_manifest",
        "lightbox.flows.json",
        "\"kind\": \"lightbox.flows\"",
        "\"steps\"",
        "\"description\"",
        "bad_flows",
    ] {
        assert!(help.contains(word), "no {word} in {help}");
    }
}

/// What "visibly" means, and which words of a name are read as a variant's,
/// is in the manual: agents read the source to learn both.
#[test]
fn the_manual_says_what_changes_visibly_and_what_reads_as_a_variant() {
    let help = |args: &[&str]| {
        let output = Command::new(BINARY).args(args).output().unwrap();
        String::from_utf8(output.stdout).unwrap()
    };
    let add = help(&["add", "--help"]);
    let threshold = format!("more than {} of 255", lightbox_core::difference::VISIBLE);
    let changed = "`changed` as an `outcome` means changed visibly";
    for word in [
        threshold.as_str(),
        "another size",
        "One pixel is enough",
        changed,
    ] {
        assert!(add.contains(word), "no {word} in {add}");
    }
    let flows = help(&["help", "flows"]);
    for word in ["`german`", "`a11y3`", "`375x667`", "`iPhone`", "`no`"] {
        assert!(flows.contains(word), "no {word} in {flows}");
    }
}

#[cfg(feature = "serve")]
#[test]
fn serve_refuses_an_address_that_is_not_loopback() {
    let scratch = Scratch::new("public");
    for listen in ["0.0.0.0:0", "[::]:0"] {
        let refused = Served::start(&scratch, &["--listen", listen]).err();
        let (answer, code) = refused.expect("refused");
        assert_eq!(answer["faults"][0]["code"], "not_loopback", "{answer}");
        assert_ne!(code, 0);
    }
}

#[cfg(feature = "serve")]
#[test]
fn serve_listens_on_dev_port_base_plus_95_and_refuses_without_either() {
    let scratch = Scratch::new("port");
    let serve = |base: Option<&str>, args: &[&str]| {
        let mut command = binary(&scratch, &[&["serve"][..], args].concat());
        match base {
            Some(base) => command.env("DEV_PORT_BASE", base),
            None => command.env_remove("DEV_PORT_BASE"),
        };
        Served::spawn(command)
    };
    let (answer, code) = serve(None, &[]).err().expect("refused");
    assert_eq!((&answer["faults"][0]["code"], code), (&"no_port".into(), 2));
    // A port free now, as DEV_PORT_BASE + 95 names it; `--port` before it.
    let free = || {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let port = free();
    let base = (port - 95).to_string();
    let served = serve(Some(&base), &[]).expect("it serves");
    assert_eq!(served.url, format!("http://127.0.0.1:{port}"));
    let other = free();
    let served = serve(Some(&base), &["--port", &other.to_string()]).expect("it serves");
    assert_eq!(served.url, format!("http://127.0.0.1:{other}"));
}

/// `lightbox submit -` of `review`, a `lightbox.review`'s JSON on stdin,
/// with `command` made ready: its answer and exit code.
fn submit(mut command: Command, review: &serde_json::Value) -> (serde_json::Value, i32) {
    use std::io::Write;
    command
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped());
    let mut child = command.spawn().expect("the binary runs");
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(review.to_string().as_bytes()).unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    let answer = serde_json::from_slice(&output.stdout).expect("one JSON object");
    (answer, output.status.code().expect("the binary exits"))
}

#[test]
fn submit_refuses_a_review_of_no_version_or_one_it_cannot_take_naming_each() {
    let scratch = Scratch::new("submit-refused");
    let review = |images: serde_json::Value| {
        serde_json::json!({
            "kind": "lightbox.review", "version": 1,
            "batch": null, "summary": "", "images": images,
        })
    };
    let nowhere = review(serde_json::json!([{
        "image": i64::MAX, "version": 1, "verdict": "pass", "comments": [],
    }]));
    let (answer, code) = submit(binary(&scratch, &["submit", "-"]), &nowhere);
    assert_eq!(
        (&answer["faults"][0]["code"], code),
        (&"not_found".into(), 1)
    );
    let message = answer["faults"][0]["message"].as_str().unwrap();
    assert!(message.contains(&i64::MAX.to_string()), "{answer}");
    assert!(
        answer["faults"][0]["fix"]
            .as_str()
            .unwrap()
            .contains("lightbox")
    );
    let blank = serde_json::json!({"geometry": {"shape": "point", "x": 0, "y": 0}, "text": " "});
    let unfit = review(serde_json::json!([
        {"image": 1, "version": 1, "verdict": null, "comments": [blank]},
        {"image": 1, "version": 1, "verdict": "pass", "comments": []},
        {"image": 2, "version": 1, "verdict": null, "comments": []},
    ]));
    let (answer, code) = submit(binary(&scratch, &["submit", "-"]), &unfit);
    assert_eq!(code, 1, "{answer}");
    let faults = answer["faults"].as_array().unwrap();
    assert_eq!(faults.len(), 3, "{answer}");
    assert!(faults.iter().all(|fault| fault["code"] == "bad_review"));
    let (answer, code) = submit(
        binary(&scratch, &["submit", "-"]),
        &review(serde_json::json!([])),
    );
    assert_eq!(
        (&answer["faults"][0]["code"], code),
        (&"bad_review".into(), 1)
    );
    let mut other = review(serde_json::json!([]));
    other["kind"] = "lightbox.other".into();
    let (answer, code) = submit(binary(&scratch, &["submit", "-"]), &other);
    assert_eq!(
        (&answer["faults"][0]["code"], code),
        (&"unknown_kind".into(), 1)
    );
    let (answer, code) = run(binary(&scratch, &["done", &i64::MAX.to_string()]));
    assert_eq!(
        (&answer["faults"][0]["code"], code),
        (&"not_found".into(), 1)
    );
    let (answer, code) = run(binary(&scratch, &["feedback", &i64::MAX.to_string()]));
    assert_eq!(
        (&answer["faults"][0]["code"], code),
        (&"not_found".into(), 1)
    );
}

#[test]
fn a_review_of_a_summary_alone_prints_it_once_and_it_is_marked_done_with_a_note() {
    let scratch = Scratch::new("summary-alone");
    let said = "做的都是些什么？整体的功能都在哪里呢？";
    let review = serde_json::json!({
        "kind": "lightbox.review", "version": 1,
        "batch": null, "summary": said, "images": [],
    });
    let (submitted, code) = submit(binary(&scratch, &["submit", "-"]), &review);
    assert_eq!(code, 0, "{submitted}");
    assert_eq!(submitted["comments"], serde_json::json!([]), "{submitted}");
    let id = submitted["review"].to_string();

    let (feedback, code) = run(binary(&scratch, &["feedback", &id]));
    let printed = serde_json::json!({"feedback": [], "summaries": [
        {"review": submitted["review"], "summary": said},
    ], "texts": []});
    assert_eq!((&feedback, code), (&printed, 0));
    let (again, code) = run(binary(&scratch, &["feedback", &id]));
    let none = serde_json::json!({"feedback": [], "summaries": [], "texts": []});
    assert_eq!((&again, code), (&none, 0));

    let marking = ["done", "--summary", &id, "--note", "listed the features"];
    let (marked, code) = run(binary(&scratch, &marking));
    let done = serde_json::json!({
        "review": submitted["review"], "state": "done", "note": "listed the features",
    });
    assert_eq!((&marked, code), (&done, 0));
    let (marked, code) = run(binary(
        &scratch,
        &["done", "--summary", &i64::MAX.to_string()],
    ));
    assert_eq!(
        (&marked["faults"][0]["code"], code),
        (&"not_found".into(), 1)
    );
    let (refused, code) = run(binary(&scratch, &["done", "1", "--summary", &id]));
    let usage = (&refused["faults"][0]["code"], code);
    assert_eq!(usage, (&"usage".into(), 2), "{refused}");

    let help = Command::new(BINARY)
        .args(["feedback", "--help"])
        .output()
        .unwrap();
    let help = String::from_utf8(help.stdout).unwrap();
    assert!(help.contains("lightbox done --summary <review>"), "{help}");
}

/// Stand-ins for the CLIs `install`, `open` and `doctor` run, in
/// `scratch/bin`, each recording its arguments as a line of
/// `scratch/calls`: `launchctl`, whose `print` succeeds while a bootstrap
/// is not booted out, and once more after its bootout (launchd takes a
/// while to let an agent go), and whose bootstrap fails while
/// `scratch/refuse` is there; and `orca`.
#[cfg(feature = "serve")]
struct StandIns {
    home: PathBuf,
    bin: PathBuf,
    calls: PathBuf,
}

#[cfg(feature = "serve")]
impl StandIns {
    fn new(scratch: &Scratch, orca: bool) -> StandIns {
        use std::os::unix::fs::PermissionsExt;
        let (home, bin) = (scratch.0.join("home"), scratch.0.join("bin"));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        let calls = scratch.0.join("calls");
        let dir = scratch.0.display();
        let standin = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/standins/launchctl");
        let launchctl = format!(
            "#!/bin/sh\nexec env FAKE_LAUNCHCTL_DIR=\"{dir}\" \"{}\" \"$@\"\n",
            standin.display()
        );
        let mut scripts = vec![("launchctl", launchctl)];
        if orca {
            let orca = format!("#!/bin/sh\necho \"orca $*\" >> {dir}/calls\necho '{{}}'\n");
            scripts.push(("orca", orca));
        }
        for (name, script) in scripts {
            let path = bin.join(name);
            std::fs::write(&path, script).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        StandIns { home, bin, calls }
    }

    /// The binary with `args`, its home and `PATH` these stand-ins', with
    /// the system's own tools after them, and `DEV_PORT_BASE` `base`.
    fn binary(&self, scratch: &Scratch, args: &[&str], base: Option<u16>) -> Command {
        let mut command = binary(scratch, args);
        command
            .env("HOME", &self.home)
            .env("PATH", format!("{}:/usr/bin:/bin", self.bin.display()));
        match base {
            Some(base) => command.env("DEV_PORT_BASE", base.to_string()),
            None => command.env_remove("DEV_PORT_BASE"),
        };
        command
    }

    /// The calls so far, and none after them.
    fn take(&self) -> Vec<String> {
        let calls = std::fs::read_to_string(&self.calls).unwrap_or_default();
        let _ = std::fs::remove_file(&self.calls);
        calls.lines().map(str::to_owned).collect()
    }
}

/// A loopback port nothing listens on now.
#[cfg(feature = "serve")]
fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

/// This user's Background domain, `user/<UID>`.
#[cfg(feature = "serve")]
fn domain() -> String {
    let output = Command::new("id").arg("-u").output().unwrap();
    format!("user/{}", String::from_utf8(output.stdout).unwrap().trim())
}

#[cfg(feature = "serve")]
#[test]
fn a_review_submitted_to_the_server_is_read_once_and_marked_done() {
    let scratch = Scratch::new("review");
    let name = unique("review");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let project = format!("example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    // Each command on the store of the server this test starts.
    let local = |args: &[&str]| {
        let mut command = binary(&scratch, args);
        command.env_remove(SERVER);
        command
    };
    let mut batches = Vec::new();
    for round in 1..=3 {
        write(
            &dir,
            "shots/a.png",
            &png(40, 30, &format!("{name}-{round}")),
        );
        let (answer, code) = run({
            let mut add = local(&["add"]);
            add.arg(&dir);
            add
        });
        assert_eq!(code, 0, "{answer}");
        batches.push(answer["batch"].clone());
    }
    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");
    let image = pictures(&batch_on(&served, &batches[2]))[0]["image"].clone();
    let said =
        |seq: i64| served.json(&format!("/images/{image}/versions/{seq}/past"))["said"].clone();
    // The page submits to its own path; the command's path answers the same.
    let to = |path: &'static str| {
        let served = &served;
        move |review: serde_json::Value| {
            let body = serde_json::json!({"command": "submit", "review": review}).to_string();
            let (status, _, answer) = served.call("POST", path, &body);
            (
                status,
                serde_json::from_slice::<serde_json::Value>(&answer).unwrap(),
            )
        }
    };
    let (post, command) = (to("/api/submit"), to("/submit"));

    let (status, passed) = post(serde_json::json!({
        "batch": batches[0], "summary": "the first is right",
        "images": [{"image": image, "version": 1, "verdict": "pass", "comments": []}],
    }));
    assert_eq!(
        (status, &passed["comments"]),
        (200, &serde_json::json!([])),
        "{passed}"
    );
    let first = &said(1);
    assert_eq!(first, &serde_json::json!([]), "a pass says nothing");

    // Comments on a point and a region, in the image's pixels.
    let point = serde_json::json!({"shape": "point", "x": 39, "y": 0});
    let region = serde_json::json!({"shape": "region", "x": 10, "y": 5, "width": 30, "height": 25});
    let (status, submitted) = post(serde_json::json!({
        "batch": batches[2], "summary": "two things to fix",
        "images": [{"image": image, "version": 3, "verdict": "needs_change", "comments": [
            {"geometry": point, "text": "the corner is clipped"},
            {"geometry": region, "text": "this card overlaps"},
        ]}],
    }));
    assert_eq!(status, 200, "{submitted}");
    let ids = submitted["comments"].as_array().unwrap().clone();
    assert_eq!(ids.len(), 2, "{submitted}");
    let review = submitted["review"].to_string();

    // A comment off the image, and a version not there, are refused.
    let off = serde_json::json!({"shape": "region", "x": 10, "y": 5, "width": 31, "height": 1});
    let (status, refused) = post(serde_json::json!({
        "batch": null, "summary": "",
        "images": [{"image": image, "version": 3, "verdict": null,
                    "comments": [{"geometry": off, "text": "past the edge"}]}],
    }));
    assert_eq!(
        (status, &refused["faults"][0]["code"]),
        (400, &"bad_review".into())
    );
    assert_eq!(
        refused["faults"][0]["message"],
        format!("a comment on image {image} version 3 is not on its 40×30 pixels")
    );
    let (status, refused) = command(serde_json::json!({
        "batch": null, "summary": "",
        "images": [{"image": image, "version": 9, "verdict": "pass", "comments": []}],
    }));
    assert_eq!(
        (status, &refused["faults"][0]["code"]),
        (404, &"not_found".into())
    );

    // `feedback` prints each unread comment once, and marks it read; its
    // `file` is the version commented on, wherever a relative `--db` is from.
    let (feedback, code) = run({
        let mut relative = local(&["feedback", &review, "--db", "store/lightbox.db"]);
        relative.current_dir(&scratch.0);
        relative
    });
    assert_eq!(code, 0, "{feedback}");
    let file = feedback["feedback"][0]["file"].as_str().expect("a file");
    assert!(Path::new(file).is_absolute(), "{file}");
    let commented = png(40, 30, &format!("{name}-3"));
    assert_eq!(std::fs::read(file).unwrap(), commented);
    let expected = serde_json::json!([
        {"id": ids[0], "review": submitted["review"], "project": project, "path": "shots/a.png",
         "version": 3, "file": file, "geometry": point, "text": "the corner is clipped",
         "verdict": "needs_change"},
        {"id": ids[1], "review": submitted["review"], "project": project, "path": "shots/a.png",
         "version": 3, "file": file, "geometry": region, "text": "this card overlaps",
         "verdict": "needs_change"},
    ]);
    assert_eq!(feedback["feedback"], expected);
    let summary =
        serde_json::json!([{"review": submitted["review"], "summary": "two things to fix"}]);
    assert_eq!(feedback["summaries"], summary);
    let none = serde_json::json!({"feedback": [], "summaries": [], "texts": []});
    let (again, code) = run(local(&["feedback", &review]));
    assert_eq!((&again, code), (&none, 0));
    // Every review's: the pass before has a summary and no comment.
    let (all, code) = run(local(&["feedback"]));
    let first = serde_json::json!({"feedback": [], "summaries": [
        {"review": passed["review"], "summary": "the first is right"},
    ], "texts": []});
    assert_eq!((&all, code), (&first, 0));
    let (all, code) = run(local(&["feedback"]));
    assert_eq!((&all, code), (&none, 0));

    // `done` marks one done with a note; the next round shows both.
    let id = ids[0].to_string();
    let (marked, code) = run(local(&["done", &id, "--note", "unclipped it"]));
    assert_eq!(code, 0, "{marked}");
    let note = serde_json::json!({"id": ids[0], "state": "done", "note": "unclipped it"});
    assert_eq!(marked, note);
    write(&dir, "shots/a.png", &png(40, 30, &format!("{name}-4")));
    let (fourth, code) = run({
        let mut add = local(&["add"]);
        add.arg(&dir);
        add
    });
    assert_eq!(code, 0, "{fourth}");
    let next = said(4);
    let states: Vec<(&serde_json::Value, &serde_json::Value, &serde_json::Value)> = next
        .as_array()
        .unwrap()
        .iter()
        .map(|comment| (&comment["version"], &comment["state"], &comment["note"]))
        .collect();
    let none = serde_json::Value::Null;
    let three = 3.into();
    let (done, read, said) = ("done".into(), "read".into(), "unclipped it".into());
    assert_eq!(states, [(&three, &read, &none), (&three, &done, &said)]);

    // A browser keeps its connection: a page read, then a review submitted
    // on it, each answered.
    let summary = format!("{name} on one connection");
    let review = serde_json::json!({"command": "submit", "review": {
        "batch": null, "summary": summary, "images": [],
    }});
    let answers = served.kept(&[
        (
            "GET",
            format!("/api/images/{image}/versions/4/past"),
            String::new(),
        ),
        ("POST", String::from("/api/submit"), review.to_string()),
    ]);
    let statuses: Vec<u16> = answers.iter().map(|(status, _)| *status).collect();
    assert_eq!(statuses, [200, 200], "{answers:?}");
    let submitted: serde_json::Value = serde_json::from_slice(&answers[1].1).unwrap();
    assert!(submitted["review"].is_i64(), "{submitted}");

    // A review past 2 KiB is taken; one past 1 MiB is refused unparsed.
    let sized = |bytes: usize| {
        let review = serde_json::json!({"command": "submit", "review": {
            "batch": null, "summary": "x".repeat(bytes), "images": [],
        }});
        served.call("POST", "/api/submit", &review.to_string()).0
    };
    assert_eq!(sized(4 * 1024), 200);
    assert_eq!(sized(1024 * 1024 + 1024), 413);
}

/// A stand-in for the issue tracker's CLI, `factorium`, in `scratch/bin`:
/// `checkout list` answers `scratch/checkouts.json`; `issue add` records
/// its arguments as a line of `scratch/issues` and its stdin as
/// `scratch/body-<line>`, then answers the issue's number, 40 past the
/// line's, or fails while `scratch/fail` is there; while
/// `scratch/duplicate.json` is there, an `issue add` naming no
/// `--distinct-from` is refused with it on stdout, as factorium refuses
/// `maybe_duplicate`. `scratch/state-<number>` holds an issue's state,
/// `ready` once filed ([`stand`]): `issue list` answers those not `closed`,
/// the oldest first; `issue comment … --unless-landing` is refused by the
/// code of one `landing`, `closed` or `waiting_for_human`, else adds the
/// text to `scratch/comments-<number>` as JSON, which `issue show` answers.
/// While `scratch/lost` is there a comment is recorded and its answer lost;
/// while `scratch/deaf` is, none is recorded and it fails; while
/// `scratch/list-out` is, `issue list` prints it and exits 0. Answers its
/// directory.
#[cfg(feature = "serve")]
fn tracker(scratch: &Scratch, checkouts: &serde_json::Value) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let bin = scratch.0.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(scratch.0.join("checkouts.json"), checkouts.to_string()).unwrap();
    let dir = scratch.0.display();
    let standin = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/standins/factorium");
    let script = format!(
        "#!/bin/sh\nexec env FAKE_FACTORIUM_DIR=\"{dir}\" \"{}\" \"$@\"\n",
        standin.display()
    );
    let path = bin.join("factorium");
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

/// Puts the stand-in tracker's issue `number` in `state`.
#[cfg(feature = "serve")]
fn stand(scratch: &Scratch, number: u64, state: &str) {
    std::fs::write(scratch.0.join(format!("state-{number}")), state).unwrap();
}

/// The comments the stand-in tracker's issue `number` holds, the first first.
#[cfg(feature = "serve")]
fn remarks(scratch: &Scratch, number: u64) -> Vec<String> {
    let kept = std::fs::read_to_string(scratch.0.join(format!("comments-{number}")));
    let lines = kept.unwrap_or_default();
    let text = |line| serde_json::from_str::<serde_json::Value>(line).unwrap()["text"].clone();
    lines
        .lines()
        .map(|line| text(line).as_str().unwrap().to_owned())
        .collect()
}

#[cfg(feature = "serve")]
#[test]
fn a_review_joins_the_newest_review_issue_of_its_project_that_takes_work_else_is_filed() {
    let scratch = Scratch::new("join");
    let name = unique("join");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let ours = repo(&scratch, "ours", Some(&origin));
    let other = repo(&scratch, "other", Some(&format!("{origin}-other")));
    let bin = tracker(
        &scratch,
        &serde_json::json!([
            {"name": "shots", "path": ours, "base": "main"},
            {"name": "elsewhere", "path": other, "base": "main"},
        ]),
    );
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let local = |args: &[&str]| {
        let mut command = binary(&scratch, args);
        command.env_remove(SERVER).env("PATH", &path);
        command
    };
    let batch = |repo: &PathBuf| {
        write(repo, "shots/a.png", &png(40, 30, &name));
        let (answer, code) = run({
            let mut add = local(&["add"]);
            add.arg(repo);
            add
        });
        assert_eq!(code, 0, "{answer}");
        answer["batch"].clone()
    };
    let (ours, other) = (batch(&ours), batch(&other));
    let send = |batch: &serde_json::Value| {
        let (answer, code) = submit(
            local(&["submit", "-"]),
            &serde_json::json!({"kind": "lightbox.review", "version": 1, "batch": batch,
                "summary": "the corner is clipped", "images": []}),
        );
        assert_eq!(code, 0, "{answer}");
        answer
    };
    let deliver = |review: &serde_json::Value| {
        let (answer, code) = run(local(&["deliver", &review.to_string()]));
        assert_eq!(code, 0, "{answer}");
        answer
    };
    let went = |issue: &str, joined: bool| serde_json::json!({"state": "delivered", "issue": issue, "joined": joined});
    let issues = || {
        let issues = std::fs::read_to_string(scratch.0.join("issues")).unwrap_or_default();
        issues.lines().count()
    };

    // Two at the same moment, no issue open: one issue, holding both.
    std::fs::write(scratch.0.join("slow"), "").unwrap();
    let mut both = std::thread::scope(|threads| {
        let sent = [(); 2].map(|()| threads.spawn(|| send(&ours)["delivery"].clone()));
        sent.map(|one| one.join().unwrap())
    });
    std::fs::remove_file(scratch.0.join("slow")).unwrap();
    both.sort_by_key(|one| one["joined"].as_bool());
    assert_eq!(both, [went("shots#41", false), went("shots#41", true)]);
    assert_eq!((issues(), remarks(&scratch, 41).len()), (1, 1));

    // Not started, then worked on or parked: three more join it, five in all.
    for state in ["ready", "working", "parked"] {
        stand(&scratch, 41, state);
        let sent = send(&ours);
        assert_eq!(sent["delivery"], went("shots#41", true), "{state}: {sent}");
        // The comment only points: the feedback stays in the store.
        let said = remarks(&scratch, 41).pop().unwrap();
        for part in [
            format!("`lightbox feedback {}`", sent["review"]),
            format!("`lightbox done --summary {}", sent["review"]),
            String::from("acceptance now covers"),
        ] {
            assert!(said.contains(&part), "{part}: {said}");
        }
        assert!(!said.contains("the corner is clipped"), "{said}");
        // Delivered again, it changes nothing.
        let again = deliver(&sent["review"]);
        assert_eq!(again["changed"], false, "{again}");
        assert_eq!(again["delivery"], sent["delivery"], "{again}");
    }
    assert_eq!((issues(), remarks(&scratch, 41).len()), (1, 4));

    // Another project's review does not join it.
    assert_eq!(send(&other)["delivery"], went("elsewhere#42", false));

    // It can take no more: one new issue, which the next joins.
    for (at, state) in ["landing", "waiting_for_human", "closed"]
        .into_iter()
        .enumerate()
    {
        let last = if at == 0 { 41 } else { 42 + at as u64 };
        stand(&scratch, last, state);
        let next = format!("shots#{}", 43 + at);
        assert_eq!(send(&ours)["delivery"], went(&next, false), "{state}");
        assert_eq!(send(&ours)["delivery"], went(&next, true), "{state}");
    }
    assert_eq!(remarks(&scratch, 41).len(), 4, "none once it landed");

    // With several that can, the newest; that one landing, the one before.
    stand(&scratch, 41, "working");
    stand(&scratch, 43, "working");
    assert_eq!(send(&ours)["delivery"], went("shots#45", true));
    stand(&scratch, 45, "landing");
    assert_eq!(send(&ours)["delivery"], went("shots#43", true));

    // An issue lightbox filed for no review is never joined.
    stand(&scratch, 99, "working");
    assert_eq!(send(&ours)["delivery"], went("shots#43", true));

    // A comment that failed: undelivered, why, and no issue in its place.
    let (filed, held) = (issues(), remarks(&scratch, 43).len());
    std::fs::write(scratch.0.join("deaf"), "").unwrap();
    let failed = send(&ours);
    assert_eq!(failed["delivery"]["state"], "undelivered", "{failed}");
    let reason = failed["delivery"]["reason"].as_str().unwrap();
    assert!(
        reason.starts_with("`factorium issue comment` failed")
            && reason.contains("the daemon is not running"),
        "{reason}"
    );
    std::fs::remove_file(scratch.0.join("deaf")).unwrap();
    let again = deliver(&failed["review"]);
    assert_eq!(again["delivery"], went("shots#43", true), "{again}");
    assert_eq!((issues(), remarks(&scratch, 43).len()), (filed, held + 1));

    // One recorded, its answer lost, its issue closed since: the retry finds
    // it there, and gives the review no second home.
    std::fs::write(scratch.0.join("lost"), "").unwrap();
    let lost = send(&ours);
    assert_eq!(lost["delivery"]["state"], "undelivered", "{lost}");
    std::fs::remove_file(scratch.0.join("lost")).unwrap();
    stand(&scratch, 43, "closed");
    let found = deliver(&lost["review"]);
    assert_eq!(found["delivery"], went("shots#43", true), "{found}");
    assert_eq!((issues(), remarks(&scratch, 43).len()), (filed, held + 2));
}

#[cfg(feature = "serve")]
#[test]
fn a_review_is_one_issue_on_its_checkout_past_a_maybe_duplicate_else_undelivered_until_delivered_again_and_none_when_it_only_passes()
 {
    let scratch = Scratch::new("deliver");
    let name = unique("deliver");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let stray = repo(&scratch, "stray", Some(&format!("{origin}-stray")));
    // The checkouts: one of another repo, then one of the review's, its
    // origin written as scp does.
    let other = repo(&scratch, "other", Some(&format!("{origin}-other")));
    let ours = repo(
        &scratch,
        "ours",
        Some(&format!("git@example.test:lightbox-tests/{name}.git")),
    );
    let bin = tracker(
        &scratch,
        &serde_json::json!([
            {"name": "elsewhere", "path": other, "base": "main"},
            {"name": "shots", "path": ours, "base": "main"},
        ]),
    );
    // Each command on this test's own store, the stand-in on its PATH.
    let local = |args: &[&str], path: &str| {
        let mut command = binary(&scratch, args);
        command.env_remove(SERVER).env("PATH", path);
        command
    };
    let with_tracker = format!("{}:/usr/bin:/bin", bin.display());
    let mut batches = Vec::new();
    for repo in [&dir, &stray] {
        write(repo, "shots/a.png", &png(40, 30, &name));
        let (answer, code) = run({
            let mut add = local(&["add"], &with_tracker);
            add.arg(repo);
            add
        });
        assert_eq!(code, 0, "{answer}");
        batches.push(answer["batch"].clone());
    }
    let served = Served::spawn(local(&["serve", "--port", "0"], &with_tracker)).expect("it serves");
    // The image and project ids stay fixed across deliveries. Read each
    // batch once, then ask for the current desk at each assertion.
    let ids = |batch: &serde_json::Value| {
        let open = batch_on(&served, batch);
        (open["project"].clone(), pictures(&open)[0]["image"].clone())
    };
    let (ours_project, ours_image) = ids(&batches[0]);
    let (stray_project, stray_image) = ids(&batches[1]);
    let post = |path: &str, request: serde_json::Value| {
        let (status, _, answer) = served.call("POST", path, &request.to_string());
        let answer: serde_json::Value = serde_json::from_slice(&answer).unwrap();
        assert_eq!(status, 200, "{answer}");
        answer
    };
    let ask = |batch: &serde_json::Value, image: &serde_json::Value| {
        let comment = serde_json::json!({
            "geometry": {"shape": "point", "x": 1, "y": 1}, "text": "the corner is clipped",
        });
        let review = serde_json::json!({"batch": batch, "summary": "fix it", "images": [
            {"image": image, "version": 1, "verdict": "needs_change", "comments": [comment]},
        ]});
        post(
            "/api/submit",
            serde_json::json!({"command": "submit", "review": review}),
        )
    };
    let deliver =
        |review: &serde_json::Value| run(local(&["deliver", &review.to_string()], &with_tracker));
    let issues = || {
        let issues = std::fs::read_to_string(scratch.0.join("issues")).unwrap_or_default();
        issues.lines().map(str::to_owned).collect::<Vec<_>>()
    };
    let title = |review: &serde_json::Value| {
        format!(
            "Act on lightbox review {review} of example.test/lightbox-tests/{name}'s screenshots"
        )
    };

    // The reviews the desk says were not delivered, at the batch's project,
    // and that project's page.
    let undelivered = |project: &serde_json::Value| -> Vec<serde_json::Value> {
        let open = desked(&served, project);
        let reviews = open["undelivered"].as_array().cloned().unwrap_or_default();
        reviews.iter().map(|review| review["id"].clone()).collect()
    };
    let desk = |project: &serde_json::Value| served.page(&format!("/?project={project}"));

    // A review that only passes: no issue, and nothing to deliver again. Its
    // receipt says so, and the desk lists it among none not delivered.
    let review = serde_json::json!({"batch": batches[0], "summary": "", "images": [
        {"image": ours_image, "version": 1, "verdict": "pass", "comments": []}]});
    let passed = post(
        "/api/submit",
        serde_json::json!({"command": "submit", "review": review}),
    );
    let nothing = serde_json::json!({"state": "nothing_to_act_on"});
    assert_eq!(passed["delivery"], nothing, "{passed}");
    let receipt = served.page(&format!("/receipts/{}", passed["review"]));
    assert!(receipt.contains("Nothing to act on"), "{receipt}");
    assert!(
        !receipt.contains("Not delivered") && !receipt.contains("class=deliver"),
        "{receipt}"
    );
    let html = desk(&ours_project);
    assert!(!html.contains("class=deliver"), "only passed: {html}");
    let (again, code) = deliver(&passed["review"]);
    assert_eq!(
        (&again["changed"], code),
        (&false.into(), 0),
        "only passed: {again}"
    );
    assert!(
        !scratch.0.join("issues").exists(),
        "no issue is filed of a pass"
    );

    // A review of the project a checkout's origin is: one issue there,
    // its body only the commands that print the feedback and mark it done.
    let delivered = ask(&batches[0], &ours_image);
    let review = delivered["review"].clone();
    let expected = serde_json::json!({"state": "delivered", "joined": false, "issue": "shots#41"});
    assert_eq!(delivered["delivery"], expected, "{delivered}");
    let filed = format!("issue add shots {} --body-file -", title(&review));
    assert_eq!(issues(), [filed]);
    let body = std::fs::read_to_string(scratch.0.join("body-1")).unwrap();
    assert!(
        body.contains(&format!("`lightbox feedback {review}`")),
        "{body}"
    );
    assert!(body.contains("`lightbox done <id>"), "{body}");
    assert!(
        body.contains(&format!("`lightbox done --summary {review}")),
        "{body}"
    );
    assert!(
        !body.contains("the corner is clipped") && !body.contains("fix it"),
        "{body}"
    );
    let receipt = served.page(&format!("/receipts/{review}"));
    assert!(receipt.contains("shots#41"), "{receipt}");
    assert!(undelivered(&ours_project).is_empty());

    // A project no checkout's origin is: no issue, undelivered, the reason
    // on the desk.
    let strayed = ask(&batches[1], &stray_image);
    assert_eq!(strayed["delivery"]["state"], "undelivered", "{strayed}");
    let reason = strayed["delivery"]["reason"].as_str().unwrap();
    assert!(reason.contains(&format!("{name}-stray")), "{reason}");
    assert_eq!(issues().len(), 1, "no second issue");
    assert_eq!(undelivered(&stray_project), [strayed["review"].clone()]);
    let html = desk(&stray_project);
    assert!(
        html.contains("Undelivered</span>") && html.contains(reason),
        "{html}"
    );

    // The tracker failing: undelivered, with what it said, and the desk
    // offers to deliver it again beside the reason, on its receipt too.
    stand(&scratch, 41, "closed");
    std::fs::write(scratch.0.join("fail"), "").unwrap();
    let failed = ask(&batches[0], &ours_image);
    let again = failed["review"].clone();
    assert_eq!(failed["delivery"]["state"], "undelivered", "{failed}");
    let reason = failed["delivery"]["reason"].as_str().unwrap();
    assert!(
        reason.starts_with("`factorium issue add` failed"),
        "{reason}"
    );
    assert!(reason.contains("the daemon is not running"), "{reason}");
    assert_eq!(undelivered(&ours_project), std::slice::from_ref(&again));
    let button = format!("<button type=button class=deliver data-review={again}>");
    for html in [
        desk(&ours_project),
        served.page(&format!("/receipts/{again}")),
    ] {
        assert!(html.contains(&button), "{html}");
    }
    assert_eq!(issues().len(), 2);

    // Delivered again once the tracker answers, from the page's path;
    // again, from the command, it changes nothing and files nothing.
    std::fs::remove_file(scratch.0.join("fail")).unwrap();
    // Only a POST is a review's: a GET of its path reads a view, and none
    // is there.
    assert_eq!(served.call("GET", "/api/deliver", "").0, 404);
    let redelivered = post(
        "/api/deliver",
        serde_json::json!({"command": "deliver", "review": again}),
    );
    let expected = serde_json::json!({"state": "delivered", "joined": false, "issue": "shots#43"});
    let why = "the review went to shots#43 on factorium's tracker, which lightbox cannot take back";
    assert_eq!(
        redelivered,
        serde_json::json!({"review": again, "delivery": expected, "changed": true,
            "undo": null, "irreversible": why})
    );
    let unchanged = serde_json::json!({"review": again, "delivery": expected, "changed": false});
    assert_eq!(deliver(&again), (unchanged, 0));
    assert_eq!(issues().len(), 3, "no issue filed twice");
    let html = desk(&ours_project);
    assert!(!html.contains("class=deliver"), "{html}");
    let (answer, code) = deliver(&i64::MAX.into());
    assert_eq!(
        (&answer["faults"][0]["code"], code),
        (&"not_found".into(), 1)
    );

    // Refused once as a maybe duplicate: filed again, each listed issue
    // named distinct, and delivered. factorium's refusal, as it prints it:
    // the issues listed only in its message, each `- <checkout>#<n>
    // "<title>", …` with its first lines indented under it, one of them
    // naming yet another issue.
    let message = "shots has open issues other workers filed in the last `duplicate_window`; \
        one may be what you file. Answer each:\n\
        - shots#23 \"The header overlaps\", filed 2026-12-05 01:00 from shots#20:\n    \
        it overlaps\n    - shots#99 is not listed\n\
        - shots#24 \"Icons blur\", filed 2026-12-05 02:00 from worker 7:\n    blurred\n\
        Either comment on it instead (`issue comment`); or file anyway naming each listed issue \
        distinct, with why: `--distinct-from \"N: why\"`, once for each.";
    let refusal = serde_json::json!({"error": {"code": "maybe_duplicate", "message": message}});
    let refusal = serde_json::to_string_pretty(&refusal).unwrap();
    std::fs::write(scratch.0.join("duplicate.json"), refusal).unwrap();
    stand(&scratch, 43, "closed");
    let delivered = ask(&batches[0], &ours_image);
    let id = delivered["review"].clone();
    let expected = serde_json::json!({"state": "delivered", "joined": false, "issue": "shots#45"});
    assert_eq!(delivered["delivery"], expected, "{delivered}");
    let filed = format!("issue add shots {} --body-file -", title(&id));
    let why =
        format!("a person's review of renders in lightbox (review {id}), not a worker's finding");
    let distinct = format!("{filed} --distinct-from 23: {why} --distinct-from 24: {why}");
    assert_eq!(issues()[3..], [filed, distinct]);
    let body = std::fs::read_to_string(scratch.0.join("body-5")).unwrap();
    assert!(
        body.contains(&format!("`lightbox feedback {id}`")),
        "{body}"
    );

    // Killed between its filing and the store's write of it: delivered
    // again, it finds the issue filed for it, closed since, and files none.
    std::fs::remove_file(scratch.0.join("duplicate.json")).unwrap();
    stand(&scratch, 45, "closed");
    std::fs::write(scratch.0.join("killed"), "").unwrap();
    let killed = {
        use std::io::Write;
        let mut command = local(&["submit", "-"], &with_tracker);
        command
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped());
        let mut child = command.spawn().expect("the binary runs");
        let review = serde_json::json!({"kind": "lightbox.review", "version": 1,
            "batch": batches[0], "summary": "killed mid-filing", "images": []});
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(review.to_string().as_bytes()).unwrap();
        drop(stdin);
        child.wait_with_output().unwrap()
    };
    assert_eq!(killed.status.code(), None, "{killed:?}");
    std::fs::remove_file(scratch.0.join("killed")).unwrap();
    assert_eq!(issues().len(), 6);
    let review: i64 = issues()[5]
        .strip_prefix("issue add shots Act on lightbox review ")
        .and_then(|rest| rest.split(' ').next())
        .and_then(|id| id.parse().ok())
        .expect("the filing names its review");
    stand(&scratch, 46, "closed");
    // Malformed or non-array stdout from `issue list --closed` during filing
    // recovery: undelivered, `filing` kept in SQLite, and no duplicate filed.
    for (bad, expect) in [
        ("not json", "answered no JSON"),
        (r#"{"not":"a list"}"#, "answered no list"),
    ] {
        std::fs::write(scratch.0.join("list-out"), bad).unwrap();
        let (undel, code) = deliver(&review.into());
        assert_eq!(code, 0, "{undel}");
        assert_eq!(undel["delivery"]["state"], "undelivered", "{undel}");
        let reason = undel["delivery"]["reason"].as_str().unwrap();
        assert!(reason.contains(expect), "{bad}: {reason}");
        assert_eq!(issues().len(), 6, "no duplicate filed on {bad}");
        let (export, code) = run(local(&["db", "export"], &with_tracker));
        assert_eq!(code, 0, "{export}");
        let row = rows(&export, "reviews")
            .iter()
            .find(|r| r["id"] == review)
            .unwrap();
        assert_eq!(row["filing"], "shots", "filing preserved on {bad}: {row}");
    }
    std::fs::remove_file(scratch.0.join("list-out")).unwrap();
    let expected = serde_json::json!({"state": "delivered", "joined": false, "issue": "shots#46"});
    let (found, code) = deliver(&review.into());
    assert_eq!((&found["delivery"], code), (&expected, 0), "{found}");
    assert_eq!(issues().len(), 6, "a review filed once is not filed again");

    // Malformed or non-array stdout from `issue list <checkout>`: undelivered
    // and no issue filed; once valid, it joins the open review issue.
    stand(&scratch, 46, "working");
    std::fs::write(scratch.0.join("list-out"), "not json").unwrap();
    let (malformed, code) = submit(
        local(&["submit", "-"], &with_tracker),
        &serde_json::json!({"kind": "lightbox.review", "version": 1, "batch": batches[0],
            "summary": "bad open list", "images": []}),
    );
    assert_eq!(code, 0, "{malformed}");
    assert_eq!(malformed["delivery"]["state"], "undelivered", "{malformed}");
    assert!(
        malformed["delivery"]["reason"]
            .as_str()
            .unwrap()
            .contains("answered no JSON"),
        "{malformed}"
    );
    assert_eq!(issues().len(), 6, "no issue filed on invalid JSON");
    std::fs::write(scratch.0.join("list-out"), r#"{"not":"a list"}"#).unwrap();
    let (malformed_again, code) = deliver(&malformed["review"]);
    assert_eq!(code, 0, "{malformed_again}");
    assert_eq!(
        malformed_again["delivery"]["state"], "undelivered",
        "{malformed_again}"
    );
    assert!(
        malformed_again["delivery"]["reason"]
            .as_str()
            .unwrap()
            .contains("answered no list"),
        "{malformed_again}"
    );
    assert_eq!(issues().len(), 6, "no issue filed on non-array JSON");
    std::fs::remove_file(scratch.0.join("list-out")).unwrap();
    let expected = serde_json::json!({"state": "delivered", "joined": true, "issue": "shots#46"});
    let (joined, code) = deliver(&malformed["review"]);
    assert_eq!((&joined["delivery"], code), (&expected, 0), "{joined}");
    assert_eq!(issues().len(), 6, "joined instead of filing a duplicate");

    // A summary-only review against an `--empty` batch resolves its project
    // via `batches.project` and delivers normally.
    stand(&scratch, 46, "closed");
    let retired = dir.join("retired");
    std::fs::create_dir_all(&retired).unwrap();
    let (empty_added, code) = run({
        let mut add = local(&["add", "--empty"], &with_tracker);
        add.arg(&retired);
        add
    });
    assert_eq!(code, 0, "{empty_added}");
    let (empty_review, code) = submit(
        local(&["submit", "-"], &with_tracker),
        &serde_json::json!({"kind": "lightbox.review", "version": 1, "batch": empty_added["batch"],
            "summary": "the retired suite is gone", "images": []}),
    );
    assert_eq!(code, 0, "{empty_review}");
    let expected = serde_json::json!({"state": "delivered", "joined": false, "issue": "shots#47"});
    assert_eq!(empty_review["delivery"], expected, "{empty_review}");
    let filed = format!(
        "issue add shots {} --body-file -",
        title(&empty_review["review"])
    );
    assert_eq!(issues().last(), Some(&filed));

    // No tracker on this machine at all: undelivered, saying so.
    let (missing, code) = submit(
        local(&["submit", "-"], "/usr/bin:/bin"),
        &serde_json::json!({
            "kind": "lightbox.review", "version": 1, "batch": batches[0], "summary": "again",
            "images": [{"image": ours_image, "version": 1, "verdict": "pass", "comments": []}],
        }),
    );
    assert_eq!(code, 0, "{missing}");
    assert_eq!(missing["delivery"]["state"], "undelivered", "{missing}");
    let reason = missing["delivery"]["reason"].as_str().unwrap();
    assert!(reason.contains("did not run"), "{reason}");
}

#[cfg(feature = "serve")]
#[test]
fn install_writes_the_plist_and_reloads_the_agent_and_off_removes_it() {
    let scratch = Scratch::new("install");
    let stand_ins = StandIns::new(&scratch, false);
    let port = free_port();
    let base = Some(port - 95);
    let plist = stand_ins
        .home
        .join("Library/LaunchAgents/orca-studio.lightbox.plist");
    let (service, domain) = (format!("{}/orca-studio.lightbox", domain()), domain());
    let bootstrap = format!("launchctl bootstrap {domain} {}", plist.display());
    let bootout = format!("launchctl bootout {service}");

    let (answer, code) = run(stand_ins.binary(&scratch, &["install"], base));
    let expected = serde_json::json!({
        "label": "orca-studio.lightbox",
        "plist": plist.to_str().unwrap(),
        "installed": true,
        "url": format!("http://127.0.0.1:{port}"),
    });
    assert_eq!((&answer, code), (&expected, 0));
    // Booted out before the bootstrap, and waited for.
    let calls = stand_ins.take();
    assert_eq!(calls.first(), Some(&bootout), "{calls:?}");
    assert_eq!(calls.last(), Some(&bootstrap), "{calls:?}");

    // The plist, as launchd reads it: `serve` runs with the PATH install
    // ran under.
    let read = launchd_reads(&plist);
    let log = stand_ins.home.join("Library/Logs/lightbox/serve.log");
    let db = scratch.db();
    let expected = serde_json::json!({
        "Label": "orca-studio.lightbox",
        "LimitLoadToSessionType": "Background",
        "WorkingDirectory": stand_ins.home.to_str().unwrap(),
        "EnvironmentVariables": {
            "PATH": format!("{}:/usr/bin:/bin", stand_ins.bin.display()),
        },
        "ProgramArguments": [
            BINARY, "serve", "--port", port.to_string(), "--db", db.to_str().unwrap(),
        ],
        "RunAtLoad": true,
        "KeepAlive": true,
        "ThrottleInterval": 10,
        "StandardOutPath": log.to_str().unwrap(),
        "StandardErrorPath": log.to_str().unwrap(),
    });
    assert_eq!(read, expected);
    assert!(log.parent().unwrap().is_dir(), "its log's directory");

    let local = std::env::var_os(SERVER).is_none();
    if local {
        // Its PATH finds no `factorium` it may run (a file there without a
        // mode bit to run it is none): no review would be delivered.
        std::fs::write(stand_ins.bin.join("factorium"), "#!/bin/sh\n").unwrap();
        let (doctor, _) = run(stand_ins.binary(&scratch, &["doctor"], base));
        assert_eq!(doctor["agent"]["factorium"], serde_json::Value::Null);
        let finding = &doctor["findings"][1];
        let said = (finding["finding"].as_str(), finding["fix"].as_str());
        assert!(said.0.unwrap().contains("finds no `factorium`"), "{doctor}");
        assert!(said.1.unwrap().contains("lightbox install"), "{doctor}");
    }
    stand_ins.take();
    let name = unique("install");
    let dir = repo(
        &scratch,
        "repo",
        Some(&format!("https://example.test/t/{name}")),
    );
    let checkouts = serde_json::json!([{"name": "shots", "path": dir, "base": "main"}]);
    let factorium = tracker(&scratch, &checkouts).join("factorium");

    // Run again, it boots the loaded agent out, waits until launchd has let
    // it go, and loads it anew.
    let (answer, code) = run(stand_ins.binary(&scratch, &["install"], base));
    assert_eq!((&answer["installed"], code), (&true.into(), 0));
    let calls = stand_ins.take();
    let print = format!("launchctl print {service}");
    let expected = [bootout.clone(), print.clone(), print, bootstrap];
    assert_eq!(calls, expected);

    if local {
        // Loaded, and nothing answers: a finding, its fix the log; its PATH
        // finds `factorium` now.
        let (doctor, _) = run(stand_ins.binary(&scratch, &["doctor"], base));
        let agent = &doctor["agent"];
        let read = (&agent["installed"], &agent["loaded"], &agent["answers"]);
        assert_eq!(
            read,
            (&true.into(), &true.into(), &false.into()),
            "{doctor}"
        );
        assert_eq!(agent["factorium"], factorium.to_str().unwrap());
        let findings = doctor["findings"].as_array().unwrap();
        assert_eq!(findings.len(), 1, "{doctor}");
        assert!(findings[0]["fix"].as_str().unwrap().contains("serve.log"));
    }
    stand_ins.take();

    // Its `serve`, as launchd starts it, delivers a review submitted to it.
    let served = Served::spawn(as_launchd_starts(&plist)).expect("it serves");
    write(&dir, "shots/a.png", &png(40, 30, &name));
    let mut add = binary(&scratch, &["add"]);
    let (added, code) = run({
        add.env_remove(SERVER).arg(&dir);
        add
    });
    assert_eq!(code, 0, "{added}");
    let image = &pictures(&batch_on(&served, &added["batch"]))[0]["image"];
    let review = serde_json::json!({"batch": added["batch"], "summary": "fix it", "images": [
        {"image": image, "version": 1, "verdict": "needs_change", "comments": []},
    ]});
    let body = serde_json::json!({"command": "submit", "review": review}).to_string();
    let (status, _, answer) = served.call("POST", "/api/submit", &body);
    let answer: serde_json::Value = serde_json::from_slice(&answer).unwrap();
    let delivered = serde_json::json!({"state": "delivered", "joined": false, "issue": "shots#41"});
    assert_eq!((status, &answer["delivery"]), (200, &delivered), "{answer}");
    if local {
        // Serving: no finding, its port read from its plist, whatever
        // DEV_PORT_BASE the shell has.
        let (doctor, _) = run(stand_ins.binary(&scratch, &["doctor"], None));
        assert_eq!(doctor["findings"], serde_json::json!([]), "{doctor}");
        assert_eq!(doctor["agent"]["url"], served.url.as_str(), "{doctor}");
    }
    stand_ins.take();

    let (answer, code) = run(stand_ins.binary(&scratch, &["install", "--off"], None));
    let expected = serde_json::json!({
        "label": "orca-studio.lightbox",
        "plist": plist.to_str().unwrap(),
        "installed": false,
        "url": null,
    });
    assert_eq!((&answer, code), (&expected, 0));
    assert!(!plist.exists(), "--off removes the plist");
    assert_eq!(stand_ins.take().first(), Some(&bootout));

    if local {
        // Not installed is the person's choice: no finding.
        let (doctor, _) = run(stand_ins.binary(&scratch, &["doctor"], base));
        let agent = &doctor["agent"];
        assert_eq!(
            (&agent["installed"], &agent["loaded"]),
            (&false.into(), &false.into())
        );
        assert_eq!(doctor["findings"], serde_json::json!([]), "{doctor}");
    }
}

/// The plist at `plist`, as launchd reads it.
#[cfg(feature = "serve")]
fn launchd_reads(plist: &Path) -> serde_json::Value {
    let output = Command::new("plutil")
        .args(["-convert", "json", "-o", "-"])
        .arg(plist)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

/// The agent's `serve` as launchd starts it from `plist`: its arguments,
/// its working directory, and only the plist's variables, as `env -i`.
#[cfg(feature = "serve")]
fn as_launchd_starts(plist: &Path) -> Command {
    let read = launchd_reads(plist);
    let arguments: Vec<&str> = read["ProgramArguments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|arg| arg.as_str().unwrap())
        .collect();
    let mut command = Command::new(arguments[0]);
    command
        .args(&arguments[1..])
        .env_clear()
        .current_dir(read["WorkingDirectory"].as_str().unwrap());
    let variables = read["EnvironmentVariables"].as_object();
    for (name, value) in variables.into_iter().flatten() {
        command.env(name, value.as_str().unwrap());
    }
    command
}

#[cfg(feature = "serve")]
#[test]
fn install_refuses_without_a_port_base_and_names_launchctl_s_refusal() {
    let scratch = Scratch::new("install-refused");
    let stand_ins = StandIns::new(&scratch, false);
    let plist = stand_ins
        .home
        .join("Library/LaunchAgents/orca-studio.lightbox.plist");

    // Without DEV_PORT_BASE, install refuses with no_port and runs nothing.
    let (answer, code) = run(stand_ins.binary(&scratch, &["install"], None));
    assert_eq!((&answer["faults"][0]["code"], code), (&"no_port".into(), 2));
    assert!(stand_ins.take().is_empty(), "nothing is loaded");

    // Without launchctl on PATH, install fails without creating a stray plist.
    let mut no_launchctl = binary(&scratch, &["install"]);
    no_launchctl
        .env("HOME", &stand_ins.home)
        .env("PATH", "/usr/bin")
        .env("DEV_PORT_BASE", "7000");
    let (answer, code) = run(no_launchctl);
    assert_eq!(
        (&answer["faults"][0]["code"], code),
        (&"install_failed".into(), 1),
        "without launchctl: {answer}"
    );
    assert!(!plist.exists(), "stray plist written without launchctl");

    // When `id -u` fails with output or succeeds with none, install refuses
    // without touching the plist or calling launchctl.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let fake_id = stand_ins.bin.join("id");
        for (label, script) in [
            ("nonzero with output", "#!/bin/sh\necho 501\nexit 1\n"),
            ("empty output", "#!/bin/sh\nexit 0\n"),
        ] {
            std::fs::write(&fake_id, script).unwrap();
            std::fs::set_permissions(&fake_id, std::fs::Permissions::from_mode(0o755)).unwrap();
            let (answer, code) = run(stand_ins.binary(&scratch, &["install"], Some(7000)));
            assert_eq!(
                (&answer["faults"][0]["code"], code),
                (&"install_failed".into(), 1),
                "id {label}: {answer}"
            );
            assert!(
                answer["error"]
                    .as_str()
                    .unwrap()
                    .contains("it named no user id"),
                "id {label}: {answer}"
            );
            assert!(!plist.exists(), "id {label}: stray plist written");
            assert!(stand_ins.take().is_empty(), "id {label}: launchctl called");
        }
        std::fs::remove_file(&fake_id).unwrap();
    }

    // When bootstrap fails on a fresh install, launchctl's refusal is named
    // and the newly created plist is removed.
    std::fs::write(scratch.0.join("refuse"), "").unwrap();
    let (answer, code) = run(stand_ins.binary(&scratch, &["install"], Some(7000)));
    assert_eq!(answer["faults"][0]["code"], "install_failed", "{answer}");
    assert_eq!(code, 1);
    let error = answer["error"].as_str().unwrap();
    assert!(error.contains("Bootstrap failed: 5"), "{answer}");
    let fix = answer["faults"][0]["fix"].as_str().unwrap();
    assert!(fix.contains("launchctl print"), "{answer}");
    assert!(
        !plist.exists(),
        "stray plist left after fresh bootstrap failure"
    );
    std::fs::remove_file(scratch.0.join("refuse")).unwrap();

    // From launchd's working directory the same link and store must
    // resolve even when install was given both as relative paths.
    #[cfg(unix)]
    {
        let rel_dir = scratch.0.join("rel-bin");
        std::fs::create_dir_all(&rel_dir).unwrap();
        let symlink = rel_dir.join("lightbox");
        std::os::unix::fs::symlink(BINARY, &symlink).unwrap();
        let mut relative = binary_at(Path::new("./rel-bin/lightbox"), &scratch, &["install"]);
        relative
            .current_dir(&scratch.0)
            .env(DB, "relative.db")
            .env("HOME", &stand_ins.home)
            .env("PATH", format!("{}:/usr/bin:/bin", stand_ins.bin.display()))
            .env("DEV_PORT_BASE", "7000");
        let (answer, code) = run(relative);
        assert_eq!(code, 0, "relative symlink install: {answer}");
        let read = launchd_reads(&plist);
        let db = scratch.0.join("relative.db");
        assert_eq!(
            read["ProgramArguments"],
            serde_json::json!([symlink, "serve", "--port", "7095", "--db", db]),
            "{read}"
        );

        // A failed re-install keeps the existing plist.
        std::fs::write(scratch.0.join("refuse"), "").unwrap();
        let (answer, code) = run(stand_ins.binary(&scratch, &["install"], Some(7000)));
        assert_eq!(
            (&answer["faults"][0]["code"], code),
            (&"install_failed".into(), 1),
            "re-install failure: {answer}"
        );
        assert!(
            plist.exists(),
            "existing plist was removed on failed re-install"
        );
    }
}

#[cfg(feature = "serve")]
#[test]
fn open_shows_the_page_in_orca_else_answers_it_and_refuses_when_nothing_serves() {
    let scratch = Scratch::new("open");
    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");
    let port: u16 = served.url.rsplit(':').next().unwrap().parse().unwrap();
    let base = Some(port - 95);

    let with_orca = StandIns::new(&scratch, true);
    let (answer, code) = run(with_orca.binary(&scratch, &["open", "--batch", "7"], base));
    let page = format!("http://127.0.0.1:{port}/?batch=7");
    let expected = serde_json::json!({"url": page, "orca": true, "ssh": null});
    assert_eq!((&answer, code), (&expected, 0));
    assert_eq!(with_orca.take(), [format!("orca tab create --url {page}")]);

    if std::env::var_os(SERVER).is_none() {
        let (doctor, _) = run(with_orca.binary(&scratch, &["doctor"], base));
        let url = format!("http://127.0.0.1:{port}");
        let read = (&doctor["agent"]["url"], &doctor["agent"]["answers"]);
        assert_eq!(read, (&url.into(), &true.into()), "{doctor}");
    }

    let other = Scratch::new("open-without-orca");
    let without = StandIns::new(&other, false);
    let (answer, code) = run(without.binary(&scratch, &["open"], base));
    let expected = serde_json::json!({
        "url": format!("http://127.0.0.1:{port}/"),
        "orca": false,
        "ssh": format!("ssh -L {port}:127.0.0.1:{port} <this host>"),
    });
    assert_eq!((&answer, code), (&expected, 0));

    let silent = free_port();
    let (answer, code) = run(with_orca.binary(&scratch, &["open"], Some(silent - 95)));
    assert_eq!(
        (&answer["faults"][0]["code"], code),
        (&"not_serving".into(), 1)
    );
    let fix = answer["faults"][0]["fix"].as_str().unwrap();
    assert!(fix.contains("lightbox install"), "{answer}");
    let calls = with_orca.take();
    let orca = calls.iter().filter(|call| call.starts_with("orca"));
    assert_eq!(orca.count(), 0, "orca is not run: {calls:?}");
}

/// `lightbox review` of `dir`, run by `command` made ready, started: it
/// says on stderr which review it waits for, and where its page is.
#[cfg(feature = "serve")]
fn reviewing(mut command: Command, dir: &Path) -> (std::process::Child, serde_json::Value) {
    use std::io::BufRead;
    command
        .arg(dir)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = command.spawn().expect("review starts");
    let mut line = String::new();
    std::io::BufReader::new(child.stderr.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    match serde_json::from_str(&line) {
        Ok(waiting) => (child, waiting),
        Err(_) => {
            let output = child.wait_with_output().unwrap();
            panic!("no waiting line: {line:?}, {output:?}")
        }
    }
}

/// The review of `batch` a person submits on `served`'s desk: a
/// comment on a point of its one image, `text`.
#[cfg(feature = "serve")]
fn submit_on_page(served: &Served, batch: &serde_json::Value, text: &str) -> serde_json::Value {
    let image = &pictures(&batch_on(served, batch))[0]["image"];
    let body = serde_json::json!({"command": "submit", "review": {
        "batch": batch, "summary": "one thing",
        "images": [{"image": image, "version": 1, "verdict": "needs_change", "comments": [
            {"geometry": {"shape": "point", "x": 1, "y": 2}, "text": text},
        ]}],
    }});
    let (status, _, answer) = served.call("POST", "/api/submit", &body.to_string());
    let answer: serde_json::Value = serde_json::from_slice(&answer).unwrap();
    assert_eq!(status, 200, "{answer}");
    answer
}

#[cfg(feature = "serve")]
#[test]
fn review_adds_opens_its_batch_on_the_desk_waits_for_the_submit_and_prints_its_feedback() {
    let scratch = Scratch::new("review-waits");
    let name = unique("review-waits");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    write(&dir, "shots/a.png", &png(40, 30, &name));
    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");
    let port: u16 = served.url.rsplit(':').next().unwrap().parse().unwrap();
    let stand_ins = StandIns::new(&scratch, true);

    // On this machine's store, `serve` at DEV_PORT_BASE plus 95.
    let mut command = stand_ins.binary(
        &scratch,
        &["review", "--submitter", "trot-cli"],
        Some(port - 95),
    );
    command.env_remove(SERVER);
    let (child, waiting) = reviewing(command, &dir);
    let batch = &waiting["batch"];
    let page = format!("http://127.0.0.1:{port}/?batch={batch}");
    assert_eq!(waiting["url"], page.as_str(), "{waiting}");
    assert_eq!(stand_ins.take(), [format!("orca tab create --url {page}")]);
    // The desk says who asks, and from where.
    let html = served.page(&format!("/?batch={batch}"));
    let commit = git(&scratch, &dir, &["rev-parse", "HEAD"]);
    let asks = format!(
        "trot-cli on main <code>{}</code> wants your review of batch #{batch}, <time ",
        &commit[..7]
    );
    assert!(html.contains(&asks), "{asks}: {html}");

    let receipt = format!("/receipts/{}", waiting["waiting"]);
    assert_eq!(served.call("GET", &receipt, "").0, 404, "none yet");
    let submitted = submit_on_page(&served, batch, "the corner is clipped");
    let receipt = served.page(&receipt);
    assert!(receipt.contains("The agent has it"), "{receipt}");
    // The comment beside a crop around its mark.
    assert!(
        receipt.contains("<li class=record><span class=crop data-sha256=")
            && receipt.contains("data-geometry="),
        "{receipt}"
    );
    let open = batch_on(&served, batch);
    assert!(open["batch"]["review"].is_null(), "no agent waits: {open}");
    assert_eq!(
        submitted["review"], waiting["waiting"],
        "the review it waits for"
    );
    let output = child.wait_with_output().unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&output.stdout).expect("one JSON");
    assert_eq!(output.status.code(), Some(0), "{answer}");
    let feedback = answer["feedback"].as_array().expect("feedback's shape");
    assert_eq!(feedback.len(), 1, "{answer}");
    assert_eq!(feedback[0]["review"], waiting["waiting"]);
    assert_eq!(feedback[0]["text"], "the corner is clipped");
    assert_eq!(feedback[0]["path"], "shots/a.png");

    // Printed is read.
    let review = waiting["waiting"].to_string();
    let mut again = binary(&scratch, &["feedback", &review]);
    again.env_remove(SERVER);
    assert_eq!(
        run(again),
        (
            serde_json::json!({"feedback": [], "summaries": [], "texts": []}),
            0
        )
    );
}

#[cfg(feature = "serve")]
#[test]
fn review_times_out_with_its_own_code_and_the_review_is_read_later_never_delivered() {
    let scratch = Scratch::new("review-times-out");
    let name = unique("review-times-out");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    write(&dir, "shots/a.png", &png(40, 30, &name));
    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");
    let on_server = |args: &[&str]| {
        let mut command = binary(&scratch, args);
        command.arg("--server").arg(&served.url);
        command
    };
    let (answer, code) = run(on_server(&["review", "--timeout", "soon", "x.png"]));
    assert_eq!((&answer["faults"][0]["code"], code), (&"usage".into(), 2));

    // No orca on its PATH: the page is only said.
    let stand_ins = StandIns::new(&scratch, false);
    let mut command = stand_ins.binary(&scratch, &["review", "--timeout", "1s"], None);
    command.arg("--server").arg(&served.url);
    let (child, waiting) = reviewing(command, &dir);
    assert_eq!(waiting["orca"], false, "{waiting}");
    let output = child.wait_with_output().unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&output.stdout).expect("one JSON");
    assert_eq!(output.status.code(), Some(3), "{answer}");
    assert_eq!(answer["faults"][0]["code"], "timed_out", "{answer}");
    let review = waiting["waiting"].to_string();
    let error = answer["error"].as_str().unwrap();
    assert!(error.contains(&format!("review {review}")), "{answer}");

    // Submitted later, it is read with `feedback`.
    let late = submit_on_page(&served, &waiting["batch"], "submitted late");
    // A review an agent waits for goes to it, never to an issue.
    let delivered = serde_json::json!({"state": "delivered", "joined": false, "issue": null});
    assert_eq!(late["delivery"], delivered, "{late}");
    let (feedback, code) = run(on_server(&["feedback", &review]));
    assert_eq!(code, 0, "{feedback}");
    assert_eq!(
        feedback["feedback"][0]["text"], "submitted late",
        "{feedback}"
    );

    // Its batch was awaited, and no agent waits there once it is submitted.
    let (export, code) = run(on_server(&["db", "export"]));
    assert_eq!(code, 0, "{export}");
    let batch = rows(&export, "batches")
        .iter()
        .find(|row| row["id"] == waiting["batch"]);
    assert_eq!(batch.unwrap()["awaited"], 1, "{export}");
    let open = batch_on(&served, &waiting["batch"]);
    assert_eq!(open["awaited"], serde_json::json!([]), "{open}");
    assert!(open["batch"]["review"].is_null(), "{open}");
}

/// A stand-in for `serve`'s health check on loopback: `/healthz` answers
/// 200 once `healthy` holds, 503 before. Its port.
#[cfg(feature = "local")]
fn health(healthy: std::sync::Arc<std::sync::atomic::AtomicBool>) -> u16 {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = stream.read(&mut [0u8; 1024]);
            let status = match healthy.load(std::sync::atomic::Ordering::SeqCst) {
                true => "200 OK",
                false => "503 Service Unavailable",
            };
            let head = format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\n\r\n");
            let _ = stream.write_all(head.as_bytes());
        }
    });
    port
}

#[cfg(feature = "local")]
#[test]
fn review_in_process_is_refused_until_serve_answers_then_waits_out_its_timeout() {
    let scratch = Scratch::new("review-local");
    let name = unique("review-local");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    write(&dir, "shots/a.png", &png(40, 30, &name));
    let healthy = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let port = health(healthy.clone());
    // The store's own, no server; no orca on the PATH.
    let reviewing = || {
        let mut command = binary(&scratch, &["review", "--timeout", "1s"]);
        command
            .arg(&dir)
            .env_remove(SERVER)
            .env("DEV_PORT_BASE", (port - 95).to_string())
            .env("PATH", "/usr/bin:/bin");
        command
    };
    let (answer, code) = run(reviewing());
    assert_eq!(
        (&answer["faults"][0]["code"], code),
        (&"not_serving".into(), 1),
        "{answer}"
    );

    // A review already in the store: the one it opens is another. Every
    // command here is on the test's own store, never a server's.
    let local = |args: &[&str]| {
        let mut command = binary(&scratch, args);
        command.env_remove(SERVER);
        command
    };
    let mut command = local(&["add"]);
    command.arg(dir.join("shots"));
    let (added, code) = run(command);
    assert_eq!(code, 0, "{added}");
    let (_, version) = outcome(&added, "shots/a.png");
    let (export, code) = run(local(&["db", "export"]));
    assert_eq!(code, 0, "{export}");
    let image = rows(&export, "images")[0]["id"].clone();
    let earlier = serde_json::json!({
        "kind": "lightbox.review", "version": 1, "batch": added["batch"], "summary": "",
        "images": [{"image": image, "version": version, "verdict": "pass", "comments": []}],
    });
    let (earlier, code) = submit(local(&["submit", "-"]), &earlier);
    assert_eq!(code, 0, "{earlier}");

    healthy.store(true, std::sync::atomic::Ordering::SeqCst);
    let started = std::time::Instant::now();
    let output = reviewing().output().unwrap();
    let elapsed = started.elapsed();
    let answer: serde_json::Value = serde_json::from_slice(&output.stdout).expect("one JSON");
    let said = String::from_utf8(output.stderr).unwrap();
    let waiting: serde_json::Value = serde_json::from_str(said.lines().next().unwrap())
        .unwrap_or_else(|_| panic!("no waiting line: {said}"));
    assert_eq!(
        (&answer["faults"][0]["code"], output.status.code()),
        (&"timed_out".into(), Some(3)),
        "{answer}"
    );
    assert!(elapsed >= std::time::Duration::from_secs(1), "{elapsed:?}");
    assert_ne!(waiting["waiting"], earlier["review"], "{waiting}");
    let error = answer["error"].as_str().unwrap();
    let named = format!("review {} was", waiting["waiting"]);
    assert!(error.contains(&named), "{answer}");
}

/// Every `lightbox <command>` the skill names, in a code span, is a command
/// `lightbox --help` lists: the skill only sends the agent to the manual.
/// Only the all-in-one build lists `install` and `open`, so only it checks.
#[cfg(feature = "serve")]
#[test]
fn every_command_the_skill_names_is_in_help() {
    let skill = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills/lightbox/SKILL.md");
    let skill = std::fs::read_to_string(skill).expect("the skill");
    let output = Command::new(BINARY).arg("--help").output().unwrap();
    let help = String::from_utf8(output.stdout).expect("help is UTF-8");
    let named: Vec<&str> = skill
        .split('`')
        .skip(1)
        .step_by(2)
        .filter_map(|span| span.strip_prefix("lightbox "))
        .filter_map(|rest| rest.split_whitespace().next())
        .filter(|word| !word.starts_with(['-', '<', '[']))
        .collect();
    assert!(named.contains(&"add"), "the skill names {named:?}");
    let missing: Vec<&&str> = named
        .iter()
        .filter(|command| !help.contains(&format!("- `lightbox {command}`:")))
        .collect();
    assert!(missing.is_empty(), "not in `lightbox --help`: {missing:?}");
}

/// The release this binary is, as `lightbox --version` names it.
#[cfg(feature = "serve")]
fn release() -> String {
    let output = Command::new(BINARY).arg("--version").output().unwrap();
    let said = String::from_utf8(output.stdout).unwrap();
    said.trim().trim_start_matches("lightbox ").to_owned()
}

/// How often `serve` looks whether its binary was replaced, in seconds, as
/// `lightbox install --help` states it.
#[cfg(feature = "serve")]
fn noticed_within() -> u64 {
    let output = Command::new(BINARY)
        .args(["install", "--help"])
        .output()
        .unwrap();
    let help = String::from_utf8(output.stdout).unwrap();
    let (_, after) = help
        .split_once("looks every ")
        .expect("install --help states how often serve looks");
    let seconds = after.split(' ').next().unwrap();
    seconds.parse().expect("a whole number of seconds")
}

#[cfg(feature = "serve")]
#[test]
fn serve_ends_once_its_binary_is_replaced_and_started_again_answers_from_the_new_one() {
    let scratch = Scratch::new("replaced");
    let bin = scratch.0.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let program = bin.join("lightbox");
    std::fs::copy(BINARY, &program).unwrap();
    let port = free_port().to_string();
    let start = || {
        let command = binary_at(&program, &scratch, &["serve", "--port", &port]);
        Served::spawn(command).expect("it serves")
    };
    let mut served = start();
    assert_eq!(served.json("/version")["version"], release().as_str());

    // Upgraded as an installer does: the new file written beside it, then
    // renamed over it.
    let upgrade = bin.join("lightbox.new");
    std::fs::copy(BINARY, &upgrade).unwrap();
    std::fs::rename(&upgrade, &program).unwrap();
    let replaced = std::time::Instant::now();
    let bound = std::time::Duration::from_secs(noticed_within() + 3);
    let status = loop {
        if let Some(status) = served.child.try_wait().unwrap() {
            break status;
        }
        assert!(
            replaced.elapsed() < bound,
            "serve still runs after {bound:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    assert!(status.success(), "it drains and exits 0: {status:?}");

    // Started again from its path, as launchd's KeepAlive does, it is the
    // new file that runs.
    let served = start();
    assert_eq!(served.json("/version")["version"], release().as_str());
}

#[cfg(feature = "serve")]
#[test]
fn a_command_from_a_newer_client_is_refused_naming_both_releases() {
    let scratch = Scratch::new("newer-client");
    let served = Served::start(&scratch, &["--listen", "127.0.0.1:0"]).expect("it serves");
    let ours = release();
    let doctor = r#"{"command":"doctor"}"#;
    let newer = "Lightbox-Version: 999.0.0\r\n";
    let (status, _, body) = served.call_with("POST", "/doctor", newer, doctor);
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(answer["faults"][0]["code"], "server_outdated", "{answer}");
    assert_eq!(status, 409, "{answer}");
    let error = answer["error"].as_str().unwrap();
    assert!(
        error.contains("999.0.0") && error.contains(&ours),
        "{answer}"
    );
    // Its own release, an older one, or none: answered.
    let same = format!("Lightbox-Version: {ours}\r\n");
    for headers in [same.as_str(), "Lightbox-Version: 0.0.1\r\n", ""] {
        let (status, _, body) = served.call_with("POST", "/doctor", headers, doctor);
        assert_eq!(status, 200, "{headers}: {}", String::from_utf8_lossy(&body));
    }
}

/// A stand-in for a `serve` of another release on loopback at `port`: it
/// answers its health check, and `/api/version` with `version`.
#[cfg(feature = "serve")]
fn old_serve(port: u16, version: &'static str) {
    let server = tiny_http::Server::http(("127.0.0.1", port)).unwrap();
    std::thread::spawn(move || {
        for request in server.incoming_requests() {
            let body = match request.url() {
                "/api/version" => serde_json::json!({ "version": version }),
                _ => serde_json::json!({}),
            };
            let _ = request.respond(tiny_http::Response::from_string(body.to_string()));
        }
    });
}

#[cfg(feature = "serve")]
#[test]
fn doctor_finds_a_serve_of_another_release_than_its_own() {
    if std::env::var_os(SERVER).is_some() {
        // `doctor` reads the server's machine, not this one.
        return;
    }
    let scratch = Scratch::new("old-serve");
    let port = free_port();
    // The agent installed, its plist naming the port.
    let agents = scratch.0.join("home/Library/LaunchAgents");
    std::fs::create_dir_all(&agents).unwrap();
    let plist = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>\n<key>Label</key><string>orca-studio.lightbox</string>\n<key>ProgramArguments</key><array><string>{BINARY}</string><string>serve</string><string>--port</string><string>{port}</string></array>\n</dict></plist>\n"
    );
    std::fs::write(agents.join("orca-studio.lightbox.plist"), plist).unwrap();
    old_serve(port, "0.0.1");
    let (doctor, code) = run(binary(&scratch, &["doctor"]));
    assert_eq!(code, 0);
    assert_eq!(doctor["agent"]["version"], "0.0.1", "{doctor}");
    let ours = release();
    let findings = doctor["findings"].as_array().unwrap();
    let outdated = findings.iter().find(|finding| {
        let finding = finding["finding"].as_str().unwrap();
        finding.contains("0.0.1") && finding.contains(&ours)
    });
    let outdated = outdated.unwrap_or_else(|| panic!("no finding names both releases: {doctor}"));
    assert!(
        outdated["fix"].as_str().unwrap().contains("kickstart"),
        "{doctor}"
    );
}

/// The entries of `inbox`'s answer of the project `origin`.
#[cfg(feature = "serve")]
fn inboxed(inbox: &serde_json::Value, origin: &str) -> Vec<serde_json::Value> {
    let project = origin.trim_start_matches("https://");
    let entries = inbox["inbox"].as_array().expect("inbox's shape");
    let mine = entries.iter().filter(|entry| entry["project"] == project);
    mine.cloned().collect()
}

#[cfg(feature = "serve")]
#[test]
fn inbox_lists_each_project_with_pictures_to_look_at_folded_across_batches_and_the_reviews_awaited()
{
    let scratch = Scratch::new("inbox");
    let name = unique("inbox");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");
    let on_server = |args: &[&str]| {
        let mut command = binary(&scratch, args);
        command.arg("--server").arg(&served.url);
        command
    };
    let inbox = || {
        let (answer, code) = run(on_server(&["inbox"]));
        assert_eq!(code, 0, "{answer}");
        inboxed(&answer, &origin)
    };
    let add_here = |files: &[&Path]| {
        let mut command = on_server(&["add"]);
        command.args(files);
        let (answer, code) = run(command);
        assert_eq!(code, 0, "{answer}");
        answer
    };

    // Two new images: both are to be looked at.
    let a = write(&dir, "shots/a.png", &png(4, 3, &format!("{name}a1")));
    let b = write(&dir, "shots/b.png", &png(4, 3, &format!("{name}b1")));
    add_here(&[&a, &b]);
    let entries = inbox();
    assert_eq!(entries.len(), 1, "{entries:?}");
    let entry = &entries[0];
    let counts = |acted: u32, changed: u32, never: u32| serde_json::json!({"acted": acted, "changed": changed, "never": never});
    assert_eq!(entry["alignment"], counts(0, 0, 2), "{entry}");
    assert_eq!(entry["pending"], serde_json::json!({"text": 0}), "{entry}");
    assert!(entry["since"].is_null(), "no text item waits: {entry}");
    assert_eq!(entry["awaited"], serde_json::json!([]), "{entry}");
    let page = format!("/?project={}", entry["id"]);
    assert_eq!(entry["page"], page.as_str(), "{entry}");
    let shown = desked(&served, &entry["id"]);
    let images = pictures(&shown);
    let id = |path: &str| {
        let image = images.iter().find(|image| image["path"] == path);
        image.unwrap_or_else(|| panic!("{path} in {shown}"))["image"].clone()
    };
    let b_id = id("shots/b.png");
    assert_eq!(images[0]["alignment"]["level"], "never", "{shown}");
    assert_eq!(shown["cards"][0]["key"], "directory:shots", "{shown}");

    // One looked at, one asked to change: neither is left to look at.
    looked_at(&served, &images[0]);
    let review = serde_json::json!({
        "kind": "lightbox.review", "version": 1, "batch": null, "summary": "",
        "images": [{"image": b_id, "version": 1, "verdict": "needs_change", "comments": []}],
    });
    let (submitted, code) = submit(on_server(&["submit", "-"]), &review);
    assert_eq!(code, 0, "{submitted}");
    assert_eq!(inbox(), Vec::<serde_json::Value>::new());

    // Unchanged again: still none.
    add_here(&[&a, &b]);
    assert_eq!(inbox(), Vec::<serde_json::Value>::new());

    // The next versions, and a new image in a batch of its own: one entry.
    write(&dir, "shots/a.png", &png(4, 3, &format!("{name}a2")));
    write(&dir, "shots/b.png", &png(4, 3, &format!("{name}b2")));
    add_here(&[&a, &b]);
    let c = write(&dir, "shots/c.png", &png(4, 3, &format!("{name}c1")));
    add_here(&[&c]);
    let entries = inbox();
    assert_eq!(entries.len(), 1, "two batches fold into one: {entries:?}");
    assert_eq!(entries[0]["alignment"], counts(0, 0, 1), "{entries:?}");
    let shown = desked(&served, &entries[0]["id"]);
    let images = pictures(&shown);
    let latest: Vec<(&str, i64)> = images
        .iter()
        .map(|image| {
            let path = image["path"].as_str().unwrap();
            (path, image["version"]["seq"].as_i64().unwrap())
        })
        .collect();
    let expected = [("shots/a.png", 2), ("shots/b.png", 2), ("shots/c.png", 1)];
    assert_eq!(latest, expected, "{shown}");

    // A `review` past its timeout: its review stays open, awaited.
    write(&dir, "shots/a.png", &png(4, 3, &format!("{name}a3")));
    let stand_ins = StandIns::new(&scratch, false);
    let mut command = stand_ins.binary(&scratch, &["review", "--timeout", "1s"], None);
    command.arg("--server").arg(&served.url);
    let (child, waiting) = reviewing(command, &dir);
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(3), "{output:?}");
    let entries = inbox();
    assert_eq!(entries.len(), 1, "{entries:?}");
    let awaited = &entries[0]["awaited"];
    assert_eq!(awaited[0]["review"], waiting["waiting"], "{awaited}");
    assert_eq!(awaited[0]["batch"], waiting["batch"], "{awaited}");
    // Under its project's name on the desk, before its cards, leading to
    // its batch.
    let html = served.page(&page);
    let line = format!(
        "<p class=awaited data-review={}><a href=\"/?batch={}\">",
        waiting["waiting"], waiting["batch"]
    );
    let at = html.find(&line).unwrap_or_else(|| panic!("{line}: {html}"));
    assert!(at < html.find("<a class=listed").unwrap(), "{html}");
}

#[cfg(feature = "serve")]
#[test]
fn the_inbox_holds_only_landed_pictures_of_a_project_with_a_proving_branch() {
    let scratch = Scratch::new("landed");
    let name = unique("landed");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    // A project no checkout is: every batch counts, as before.
    let loose_origin = format!("{origin}-loose");
    let loose = repo(&scratch, "loose", Some(&loose_origin));
    // The worktree is the checkout too; proving as origin's was fetched.
    let stand_ins = StandIns::new(&scratch, false);
    let checkouts = serde_json::json!([
        {"name": "shots", "path": dir, "base": "main", "proving": "proving"},
    ]);
    let bin = tracker(&scratch, &checkouts);
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let mut serve = binary(&scratch, &["serve", "--port", "0"]);
    serve.env_remove(SERVER).env("PATH", &path);
    let served = Served::spawn(serve).expect("it serves");
    let land = |at: &str| {
        git(
            &scratch,
            &dir,
            &["update-ref", "refs/remotes/origin/proving", at],
        );
    };
    land("main");
    let add_here = |repo: &Path, paths: &[&Path]| {
        let mut command = binary(&scratch, &["add", "--server", &served.url]);
        command.args(paths);
        let (answer, code) = run(command);
        assert_eq!(code, 0, "{answer}");
        assert!(answer["batch"].is_i64(), "{answer} of {}", repo.display());
        answer
    };
    let inbox = |of: &str| inboxed(&inbox_of(&served), of);
    let listed_of = |page: &serde_json::Value| -> Vec<(String, i64)> {
        (pictures(page).iter())
            .map(|image| {
                let path = image["path"].as_str().unwrap().to_owned();
                (path, image["version"]["seq"].as_i64().unwrap())
            })
            .collect()
    };
    let listed = |of: &str| -> Vec<(String, i64)> {
        let Some(entry) = inbox(of).pop() else {
            return Vec::new();
        };
        listed_of(&desked(&served, &entry["id"]))
    };
    let one = |path: &str, seq: i64| vec![(String::from(path), seq)];

    // A batch on a side branch does not wait; one of a project no checkout
    // is does.
    git(&scratch, &dir, &["checkout", "-q", "-b", "side"]);
    commit(&scratch, &dir, "side");
    let shots = dir.join("shots");
    write(&dir, "shots/a.png", &png(4, 3, &format!("{name}a1")));
    add_here(&dir, &[&shots]);
    git(&scratch, &loose, &["checkout", "-q", "-b", "side"]);
    commit(&scratch, &loose, "side");
    let stray = write(&loose, "shots/a.png", &png(4, 3, &format!("{name}loose")));
    add_here(&loose, &[&stray]);
    assert_eq!(listed(&origin), Vec::new());
    assert_eq!(listed(&loose_origin), one("shots/a.png", 1));

    // Merged to proving, it waits, with no other add; its landing is one
    // change of the batch.
    let (exported, _) = run(binary(&scratch, &["db", "export", "--server", &served.url]));
    land("side");
    assert_eq!(listed(&origin), one("shots/a.png", 1));
    let cursor = exported["cursor"].as_str().unwrap();
    let (changes, _) = run(binary(
        &scratch,
        &["changes", "--since", cursor, "--server", &served.url],
    ));
    let changes = changes["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(
        (&changes[0]["kind"], &changes[0]["to"]["landed"]),
        (&"batch".into(), &true.into())
    );

    // From a worktree with changes not committed, at a landed commit, a
    // batch does not wait; the files it was given are no such change.
    write(&dir, "notes.txt", b"not committed");
    write(&dir, "shots/b.png", &png(4, 3, &format!("{name}b1")));
    add_here(&dir, &[&shots]);
    assert_eq!(listed(&origin), one("shots/a.png", 1));
    std::fs::remove_file(dir.join("notes.txt")).unwrap();

    // A newer version not landed neither hides nor replaces the one landed.
    commit(&scratch, &dir, "next");
    write(&dir, "shots/a.png", &png(4, 3, &format!("{name}a2")));
    let next = add_here(&dir, &[&shots]);
    assert_eq!(next["images"][0]["version"], 2, "{next}");
    assert_eq!(listed(&origin), one("shots/a.png", 1));
    let entry = inbox(&origin).pop().unwrap();
    let laid = || listed_of(&desked(&served, &entry["id"]));
    looked_at(&served, &pictures(&desked(&served, &entry["id"]))[0]);
    // Looked at, it leaves the inbox; the desk lists it still.
    assert!(inbox(&origin).is_empty());
    assert_eq!(laid(), one("shots/a.png", 1));
    land("side");
    let mut landed = laid();
    landed.sort();
    assert_eq!(
        landed,
        vec![
            (String::from("shots/a.png"), 2),
            (String::from("shots/b.png"), 1)
        ],
        "b's clean batch at that commit landed with it"
    );

    // A review an agent waits on is in the inbox, landed or not, first.
    commit(&scratch, &dir, "unlanded");
    write(&dir, "shots/c.png", &png(4, 3, &format!("{name}c1")));
    let mut command = stand_ins.binary(&scratch, &["review", "--timeout", "1s"], None);
    command.arg("--server").arg(&served.url);
    let (child, awaited) = reviewing(command, &shots);
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(3), "{output:?}");
    let entries = inbox_of(&served)["inbox"].as_array().unwrap().clone();
    let project = origin.trim_start_matches("https://");
    assert_eq!(entries[0]["project"], project, "{entries:?}");
    assert_eq!(
        entries[0]["awaited"][0]["review"], awaited["waiting"],
        "{entries:?}"
    );
    let mut still = listed(&origin);
    still.sort();
    assert_eq!(still.len(), 2, "c is not landed: {still:?}");
    // Its batch is on the desk at its own address, landed or not: what it
    // changed alone, the rest of it when asked for.
    let at = |query: &str| {
        let open = served.json(&format!("/?batch={}{query}", awaited["batch"]))["open"].clone();
        let told = |picture: &serde_json::Value| {
            let of = |name: &str| picture[name].as_str().unwrap().to_owned();
            (of("path"), of("outcome"))
        };
        let mut told: Vec<_> = pictures(&open).iter().map(told).collect();
        told.sort();
        (open, told)
    };
    let told = |path: &str, outcome: &str| (path.to_owned(), outcome.to_owned());
    let (open, changed) = at("");
    assert_eq!(open["batch"]["review"], awaited["waiting"], "{open}");
    assert_eq!(open["batch"]["unchanged"], 2, "{open}");
    assert_eq!(changed, [told("shots/c.png", "new")]);
    let (_, all) = at("&all=1");
    let unchanged = ["shots/a.png", "shots/b.png"].map(|path| told(path, "unchanged"));
    assert_eq!(
        all,
        [&unchanged[..], &[told("shots/c.png", "new")]].concat()
    );
    for unknown in ["/?batch=999999", "/?batch=x"] {
        assert_eq!(served.call("GET", unknown, "").0, 404, "{unknown}");
    }
}

#[cfg(feature = "serve")]
#[test]
fn a_landed_run_of_a_directory_deletes_what_it_lacks_until_one_draws_it_again() {
    let scratch = Scratch::new("deleted");
    let name = unique("deleted");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let project = origin.trim_start_matches("https://");
    let dir = repo(&scratch, "repo", Some(&origin));
    let checkouts = serde_json::json!([
        {"name": "shots", "path": dir, "base": "main", "proving": "proving"},
    ]);
    let path = format!("{}:/usr/bin:/bin", tracker(&scratch, &checkouts).display());
    let mut serve = binary(&scratch, &["serve", "--port", "0"]);
    serve.env_remove(SERVER).env("PATH", &path);
    let served = Served::spawn(serve).expect("it serves");
    let on_server = |args: &[&str]| {
        run(binary(
            &scratch,
            &[args, &["--server", &served.url]].concat(),
        ))
    };
    let land = || {
        let proving = ["update-ref", "refs/remotes/origin/proving", "HEAD"];
        git(&scratch, &dir, &proving);
    };
    let shots = dir.join("shots");
    let add_here = |flags: &[&str]| {
        let shots = shots.to_str().unwrap();
        let (answer, code) = on_server(&[&["add", shots], flags].concat());
        assert_eq!(code, 0, "{answer}");
        answer["batch"].clone()
    };
    let deleted = || {
        let (answer, code) = on_server(&["deleted", project]);
        assert_eq!(code, 0, "{answer}");
        answer
    };
    let gone = || -> Vec<String> {
        let answer = deleted();
        let states = answer["screens"].as_array().unwrap().iter();
        let states = states.flat_map(|screen| screen["states"].as_array().unwrap());
        let groups = states.chain(answer["directories"].as_array().unwrap());
        groups
            .flat_map(|group| group["pictures"].as_array().unwrap())
            .map(|picture| picture["path"].as_str().unwrap().to_owned())
            .collect()
    };
    let waiting = || -> Vec<String> {
        let Some(entry) = inboxed(&inbox_of(&served), &origin).pop() else {
            return Vec::new();
        };
        let page = desked(&served, &entry["id"]);
        let mut paths: Vec<String> = (pictures(&page).iter())
            .map(|image| image["path"].as_str().unwrap().to_owned())
            .collect();
        paths.sort();
        paths
    };
    let step = |state: &str| serde_json::json!({"name": state, "description": "One line", "screen": "home", "state": state});
    let declare = |flows: serde_json::Value| {
        let file = serde_json::json!({"kind": "lightbox.flows", "version": 1, "flows": flows});
        write(&dir, "lightbox.flows.json", file.to_string().as_bytes());
        git(&scratch, &dir, &["add", "lightbox.flows.json"]);
        commit(&scratch, &dir, "flows");
    };
    let none = Vec::<String>::new();

    // Two suites, each its own directory, and a picture no manifest names.
    let (a, b) = (
        png(4, 3, &format!("{name}a")),
        png(4, 3, &format!("{name}b")),
    );
    let b_file = write(&dir, "shots/b.png", &b);
    write(&dir, "shots/a.png", &a);
    manifest(
        &shots,
        &[
            (String::from("a.png"), "home", "start", "en"),
            (String::from("b.png"), "home", "done", "en"),
        ],
    );
    let other = write(&dir, "shots-mac/c.png", &png(4, 3, &format!("{name}c")));
    git(&scratch, &dir, &["add", "."]);
    declare(serde_json::json!([
        {"name": "Sign in", "description": "In", "steps": [step("start"), step("done")]},
        {"name": "Leave", "description": "Out", "steps": [step("done")]},
    ]));
    land();
    let first = add_here(&[]);
    let (_, code) = on_server(&["add", other.parent().unwrap().to_str().unwrap()]);
    assert_eq!(code, 0);
    let all = ["shots-mac/c.png", "shots/a.png", "shots/b.png"];
    assert_eq!(waiting(), all);

    // b judged, then no longer drawn: a partial run, a file given alone, a
    // run of another directory and an unlanded run delete nothing.
    let id = served.json("/")["open"]["project"].clone();
    let inbox = desked(&served, &id);
    let b_image = pictures(&inbox)
        .iter()
        .find(|image| image["path"] == "shots/b.png")
        .unwrap()["image"]
        .clone();
    let review = serde_json::json!({
        "kind": "lightbox.review", "version": 1, "batch": null, "summary": "",
        "images": [{"image": b_image, "version": 1, "verdict": "pass", "comments": []}],
    });
    let (submitted, code) = submit(
        binary(&scratch, &["submit", "-", "--server", &served.url]),
        &review,
    );
    assert_eq!(code, 0, "{submitted}");
    std::fs::remove_file(&b_file).unwrap();
    add_here(&["--partial"]);
    for path in ["shots/a.png", "shots-mac"] {
        let (answer, code) = on_server(&["add", dir.join(path).to_str().unwrap()]);
        assert_eq!(code, 0, "{answer}");
    }
    commit(&scratch, &dir, "not landed yet");
    let dropping = add_here(&[]);
    assert_eq!(gone(), none);

    // Landed, that run deletes it; nothing it drew, and nothing of the
    // other directory.
    land();
    assert_eq!(gone(), ["shots/b.png"]);
    let answer = deleted();
    let picture = &answer["screens"][0]["states"][0]["pictures"][0];
    assert_eq!(
        answer["screens"][0]["states"][0]["state"], "done",
        "{answer}"
    );
    assert_eq!(
        (&picture["last"]["batch"], &picture["dropped"]["batch"]),
        (&first, &dropping)
    );
    assert_eq!(
        picture["dropped"]["commit"],
        git(&scratch, &dir, &["rev-parse", "HEAD"]).trim()
    );
    assert_eq!(waiting(), all[..2]);
    let count = serde_json::json!({"flows": 0, "pictures": 1});
    assert_eq!(desked(&served, &id)["deleted"], count);
    let listed = format!(
        "data-opens=/api/projects/{id}/deleted><summary>Deleted <span class=quiet>1 picture<"
    );
    assert!(served.page(&format!("/?project={id}")).contains(&listed));
    let flow = desked(&served, &id)["cards"][0].clone();
    assert_eq!(flow["steps"][1]["gap"], true, "{flow}");
    // On the desk, called by its state, then its screen and variant.
    let laid = || served.json(&format!("/projects/{id}/deleted"))["cards"].clone();
    let called = |cards: &serde_json::Value| -> Vec<(String, String)> {
        let said = |card: &serde_json::Value, of: &str| card[of].as_str().unwrap().to_owned();
        (cards.as_array().unwrap().iter())
            .map(|card| (said(card, "name"), said(card, "description")))
            .collect()
    };
    let cards = laid();
    let done = (String::from("Done"), String::from("Home, light, en"));
    assert_eq!(called(&cards), [done]);
    assert_eq!(cards[0]["key"], format!("gone:{b_image}"));
    assert_eq!(cards[0]["dropped"], picture["dropped"]);
    let shown = &cards[0]["steps"][0]["states"][0]["pictures"][0];
    assert_eq!(shown["version"], picture["version"], "{cards}");

    // Drawn again by a landed run, changed, it is back with its verdict: its
    // baseline is the version passed.
    write(&dir, "shots/b.png", &png(4, 3, &format!("{name}b2")));
    git(&scratch, &dir, &["add", "shots"]);
    commit(&scratch, &dir, "again");
    land();
    add_here(&[]);
    assert_eq!(gone(), none);
    let inbox = desked(&served, &id);
    let back = pictures(&inbox);
    let back = back
        .iter()
        .find(|image| image["path"] == "shots/b.png")
        .unwrap();
    assert_eq!(
        (&back["version"]["seq"], &back["baseline"]["verdict"]),
        (&2.into(), &"pass".into())
    );

    // A run at an older commit, another worktree's, deletes nothing newer.
    let old = scratch.0.join("old");
    git(
        &scratch,
        &dir,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            old.to_str().unwrap(),
            "HEAD~1",
        ],
    );
    std::fs::remove_file(old.join("shots/b.png")).unwrap();
    let (answer, code) = on_server(&["add", old.join("shots").to_str().unwrap()]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(gone(), none);

    // A flow and a step taken out of the file are deleted, with the last
    // picture; the last flow taken out is too.
    declare(
        serde_json::json!([{"name": "Sign in", "description": "In", "steps": [step("start")]}]),
    );
    land();
    add_here(&[]);
    let listed = |answer: &serde_json::Value| -> Vec<(String, bool, usize)> {
        let mut flows: Vec<_> = (answer["flows"].as_array().unwrap().iter())
            .map(|flow| {
                let steps = flow["steps"].as_array().unwrap();
                assert!(
                    steps.iter().all(|step| step["picture"] == "latest"),
                    "{flow}"
                );
                (
                    flow["name"].as_str().unwrap().to_owned(),
                    flow["whole"] == true,
                    steps.len(),
                )
            })
            .collect();
        flows.sort();
        flows
    };
    let (leave, signed) = (
        (String::from("Leave"), true, 1),
        (String::from("Sign in"), false, 1),
    );
    assert_eq!(listed(&deleted()), [leave.clone(), signed.clone()]);
    let pair = |name: &str, said: &str| (name.to_owned(), said.to_owned());
    let mut flows = called(&laid());
    flows.sort();
    let stays = "Only these steps are deleted: the flow stays";
    assert_eq!(
        flows,
        [pair("Leave", "The flow is deleted"), pair("Sign in", stays)]
    );
    declare(serde_json::json!([]));
    land();
    add_here(&[]);
    let whole = (String::from("Sign in"), true, 1);
    assert_eq!(listed(&deleted()), [leave, signed, whole]);

    // A picture no manifest names is called by its file's name.
    std::fs::rename(&other, other.with_file_name("d.png")).unwrap();
    git(&scratch, &dir, &["add", "."]);
    commit(&scratch, &dir, "c is d");
    land();
    let (answer, code) = on_server(&["add", other.parent().unwrap().to_str().unwrap()]);
    assert_eq!(code, 0, "{answer}");
    let last = called(&laid()).pop();
    assert_eq!(last, Some(pair("c.png", "shots-mac")));
    assert_eq!(served.call("GET", "/api/projects/0/deleted", "").0, 404);
    assert_eq!(
        on_server(&["deleted", "example.test/none"]).0["faults"][0]["code"],
        "not_found"
    );
}

#[cfg(feature = "serve")]
#[test]
fn a_run_that_says_its_directory_is_empty_retires_every_picture_known_under_it() {
    let scratch = Scratch::new("retired");
    let name = unique("retired");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let project = origin.trim_start_matches("https://");
    let dir = repo(&scratch, "repo", Some(&origin));
    let checkouts = serde_json::json!([
        {"name": "shots", "path": dir, "base": "main", "proving": "proving"},
    ]);
    let path = format!("{}:/usr/bin:/bin", tracker(&scratch, &checkouts).display());
    let mut serve = binary(&scratch, &["serve", "--port", "0"]);
    serve.env_remove(SERVER).env("PATH", &path);
    let served = Served::spawn(serve).expect("it serves");
    let on_server = |args: &[&str]| {
        run(binary(
            &scratch,
            &[args, &["--server", &served.url]].concat(),
        ))
    };
    let land = || {
        let proving = ["update-ref", "refs/remotes/origin/proving", "HEAD"];
        git(&scratch, &dir, &proving);
    };
    let gone = || -> Vec<String> {
        let (answer, code) = on_server(&["deleted", project]);
        assert_eq!(code, 0, "{answer}");
        let states = answer["screens"].as_array().unwrap().iter();
        let states = states.flat_map(|screen| screen["states"].as_array().unwrap());
        let groups = states.chain(answer["directories"].as_array().unwrap());
        let mut paths: Vec<String> = groups
            .flat_map(|group| group["pictures"].as_array().unwrap())
            .map(|picture| picture["path"].as_str().unwrap().to_owned())
            .collect();
        paths.sort();
        paths
    };
    let waiting = || -> Vec<String> {
        let Some(entry) = inboxed(&inbox_of(&served), &origin).pop() else {
            return Vec::new();
        };
        let mut paths: Vec<String> = (pictures(&desked(&served, &entry["id"])).iter())
            .map(|image| image["path"].as_str().unwrap().to_owned())
            .collect();
        paths.sort();
        paths
    };
    let added = |args: &[&str]| {
        let (answer, code) = on_server(&[&["add"], args].concat());
        assert_eq!(code, 0, "{answer}");
        answer
    };

    // Two suites; then one moves out of its directory, which is left empty.
    write(&dir, "shots/a.png", &png(4, 3, &format!("{name}a")));
    let old = dir.join("out/ar");
    write(&old, "deep/b.png", &png(4, 3, &format!("{name}b")));
    manifest(&old, &[(String::from("c.png"), "home", "start", "ar")]);
    write(&old, "c.png", &png(4, 3, &format!("{name}c")));
    git(&scratch, &dir, &["add", "."]);
    commit(&scratch, &dir, "two suites");
    land();
    added(&[dir.join("shots").to_str().unwrap()]);
    added(&[old.to_str().unwrap()]);
    let all = ["out/ar/c.png", "out/ar/deep/b.png", "shots/a.png"];
    assert_eq!(waiting(), all);
    std::fs::remove_dir_all(&old).unwrap();
    std::fs::create_dir_all(&old).unwrap();
    git(&scratch, &dir, &["add", "-A"]);
    commit(&scratch, &dir, "the suite moved");

    // Without `--empty` an empty directory holds no image to add.
    let (answer, code) = on_server(&["add", old.to_str().unwrap()]);
    assert_eq!(answer["faults"][0]["code"], "no_images", "{answer}");
    assert_ne!(code, 0);
    // With it, a directory that holds an image, or a file, is refused.
    for held in ["shots", "shots/a.png"] {
        let held = dir.join(held);
        let (answer, code) = on_server(&["add", "--empty", held.to_str().unwrap()]);
        assert_eq!(answer["faults"][0]["code"], "usage", "{answer}");
        assert_eq!(code, 2);
    }

    // Said empty, it holds no picture and deletes nothing until it lands;
    // landed, every picture known under it is deleted, and off the desk.
    let answer = added(&["--empty", old.to_str().unwrap()]);
    assert_eq!(answer["images"], serde_json::json!([]), "{answer}");
    let empty_batch = answer["batch"].as_i64().unwrap();
    let (html_status, _, _) = served.call("GET", &format!("/?batch={empty_batch}"), "");
    assert_eq!(html_status, 200, "empty batch page should return 200");
    let (api_status, _, api_body) = served.call("GET", &format!("/api/?batch={empty_batch}"), "");
    assert_eq!(api_status, 200, "empty batch api should return 200");
    let api: serde_json::Value = serde_json::from_slice(&api_body).unwrap();
    assert_eq!(api["open"]["batch"]["id"], empty_batch, "{api}");
    assert!(api["open"]["project"].is_i64(), "{api}");
    assert_eq!(gone(), Vec::<String>::new());
    land();
    assert_eq!(gone(), all[..2]);
    assert_eq!(waiting(), all[2..]);

    // A directory not there at all is retired too.
    let mac = dir.join("out/mac");
    write(&mac, "d.png", &png(4, 3, &format!("{name}d")));
    git(&scratch, &dir, &["add", "."]);
    commit(&scratch, &dir, "a mac suite");
    land();
    added(&[mac.to_str().unwrap()]);
    std::fs::remove_dir_all(&mac).unwrap();
    git(&scratch, &dir, &["add", "-A"]);
    commit(&scratch, &dir, "the mac suite dropped");
    land();
    added(&["--empty", mac.to_str().unwrap()]);
    assert_eq!(
        gone(),
        ["out/ar/c.png", "out/ar/deep/b.png", "out/mac/d.png"]
    );
}

#[cfg(unix)]
#[test]
fn add_empty_refuses_unreadable_directory_or_subdirectory_without_recording_a_batch() {
    use std::os::unix::fs::PermissionsExt;

    struct Restore(PathBuf);
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
        }
    }

    let scratch = Scratch::new("empty-unreadable");
    let name = unique("empty-unreadable");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let project = format!("example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));

    let top = dir.join("out/top");
    write(&top, "a.png", &png(4, 3, &format!("{name}-a")));
    let nested = dir.join("out/nested");
    let sub = nested.join("sub");
    write(&sub, "b.png", &png(4, 3, &format!("{name}-b")));
    git(&scratch, &dir, &["add", "."]);
    commit(&scratch, &dir, "initial");

    let (_, code) = add(&scratch, &[&top, &nested], &[]);
    assert_eq!(code, 0);

    let batches_of_project = || -> usize {
        let exported = export(&scratch);
        let Some(proj) = rows(&exported, "projects")
            .iter()
            .find(|row| row["origin"] == project)
        else {
            return 0;
        };
        let pid = &proj["id"];
        rows(&exported, "batches")
            .iter()
            .filter(|row| &row["project"] == pid)
            .count()
    };
    let before = batches_of_project();
    assert_eq!(before, 1);

    // Unreadable top-level existing directory (both 0o111 execute-only and 0o000)
    // must be refused without recording a batch.
    for mode in [0o111, 0o000] {
        let _restore = Restore(top.clone());
        std::fs::set_permissions(&top, std::fs::Permissions::from_mode(mode)).unwrap();
        let (answer, code) = add(&scratch, &[&top], &["--empty"]);
        assert_ne!(
            code, 0,
            "unreadable top-level dir (mode {mode:o}) must be refused: {answer}"
        );
        assert_eq!(batches_of_project(), before);
    }

    // A path whose parent cannot be searched is not known missing: its
    // lookup fails, and that failure is the refusal, never an empty directory.
    {
        let _restore = Restore(top.clone());
        std::fs::set_permissions(&top, std::fs::Permissions::from_mode(0o000)).unwrap();
        let (answer, code) = add(&scratch, &[&top.join("gone")], &["--empty"]);
        assert_ne!(
            code, 0,
            "a path under an unsearchable dir must be refused: {answer}"
        );
        assert!(answer.to_string().contains("Permission denied"), "{answer}");
        assert_eq!(batches_of_project(), before);
    }

    // Readable directory containing an unreadable subdirectory must be refused without recording a batch.
    {
        let _restore = Restore(sub.clone());
        std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o000)).unwrap();
        let (answer, code) = add(&scratch, &[&nested], &["--empty"]);
        assert_ne!(
            code, 0,
            "dir with unreadable subdir must be refused: {answer}"
        );
        assert_eq!(batches_of_project(), before);
    }

    // Readable empty directory and missing directory are still accepted.
    std::fs::remove_file(sub.join("b.png")).unwrap();
    let (answer, code) = add(&scratch, &[&nested], &["--empty"]);
    assert_eq!(code, 0, "readable empty dir must succeed: {answer}");
    assert_eq!(batches_of_project(), before + 1);

    std::fs::remove_dir_all(&top).unwrap();
    let (answer, code) = add(&scratch, &[&top], &["--empty"]);
    assert_eq!(code, 0, "missing dir must succeed: {answer}");
    assert_eq!(batches_of_project(), before + 2);
}

#[cfg(feature = "serve")]
#[test]
fn the_desk_opens_one_project_and_its_switcher_lists_every_one_an_awaited_review_first() {
    let scratch = Scratch::new("inbox-page");
    let name = unique("inbox-page");
    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");
    let on_server = |args: &[&str]| {
        let mut command = binary(&scratch, args);
        command.arg("--server").arg(&served.url);
        command
    };
    let origin = |repo: &str| format!("https://example.test/lightbox-tests/{name}-{repo}");
    let (a, b, c) = (
        repo(&scratch, "a", Some(&origin("a"))),
        repo(&scratch, "b", Some(&origin("b"))),
        repo(&scratch, "c", Some(&origin("c"))),
    );
    let add_here = |files: &[&Path]| {
        let mut command = on_server(&["add"]);
        command.args(files);
        let (answer, code) = run(command);
        assert_eq!(code, 0, "{answer}");
        answer
    };
    let project_of = |row: &serde_json::Value| {
        let project = row["project"].as_str().unwrap();
        project.rsplit('-').next().unwrap().to_owned()
    };
    let submit_page = |batch: &serde_json::Value, images: serde_json::Value| {
        let body = serde_json::json!({"command": "submit", "review": {
            "batch": batch, "summary": "", "images": images,
        }});
        let (status, _, answer) = served.call("POST", "/api/submit", &body.to_string());
        assert_eq!(status, 200, "{}", String::from_utf8_lossy(&answer));
    };

    // At no project's address only the browser knows which one was open:
    // its page leads there, or to the switcher's first.
    let enter = served.page("/");
    assert!(
        enter.contains("places.last() ?? \"/?project=first\""),
        "{enter}"
    );
    // Nothing yet: the desk says so.
    let html = served.page("/?project=first");
    assert!(html.contains("No pictures yet"), "{html}");
    // It is still the desk: a draft not sent is gathered there, and sent
    // from there, its receipt over it.
    assert!(
        html.contains("<script type=application/json id=laid>"),
        "{html}"
    );
    assert!(html.contains("<dialog class=receipts"), "{html}");

    // a's first picture, passed; b's, then a's next version and c's, c's
    // under a `review` past its timeout.
    let a1 = write(&a, "shots/a.png", &png(4, 3, &format!("{name}a1")));
    let first = add_here(&[&a1]);
    let a_image = pictures(&served.json("/")["open"])[0]["image"].clone();
    let pass =
        serde_json::json!([{"image": a_image, "version": 1, "verdict": "pass", "comments": []}]);
    submit_page(&first["batch"], pass);
    let b1 = write(&b, "shots/b.png", &png(4, 3, &format!("{name}b1")));
    add_here(&[&b1]);
    write(&a, "shots/a.png", &png(4, 3, &format!("{name}a2")));
    add_here(&[&a1]);
    // c's picture wide enough that its crop, the top of it, is not empty.
    write(&c, "shots/c.png", &png(64, 3, &format!("{name}c1")));
    let stand_ins = StandIns::new(&scratch, false);
    let mut command = stand_ins.binary(&scratch, &["review", "--timeout", "1s"], None);
    command.arg("--server").arg(&served.url);
    let (child, waiting) = reviewing(command, &c);
    assert_eq!(child.wait_with_output().unwrap().status.code(), Some(3));

    // Asked for no project, or one it does not know, the desk opens the
    // switcher's first: the one an agent waits on, then by name.
    let (inbox, code) = run(on_server(&["inbox"]));
    assert_eq!(code, 0, "{inbox}");
    let home = served.json("/");
    assert_eq!(home, served.json("/?project=999999"));
    let switcher = |home: &serde_json::Value| -> Vec<String> {
        let projects = home["projects"].as_array().unwrap();
        projects.iter().map(project_of).collect()
    };
    assert_eq!(switcher(&home), ["c", "a", "b"], "{home}");
    let id = |at: usize| home["projects"][at]["id"].clone();
    let (c_id, a_id, b_id) = (id(0), id(1), id(2));
    assert_eq!(home["open"]["project"], c_id, "{home}");
    let awaited = &home["open"]["awaited"];
    assert_eq!(awaited[0]["review"], waiting["waiting"], "{home}");
    // `lightbox inbox` answers of every project, so too.
    let rows = inbox["inbox"].as_array().unwrap();
    let order: Vec<String> = rows.iter().map(project_of).collect();
    assert_eq!(order, ["c", "a", "b"], "{inbox}");
    // Opened on c, no other has news; on a, c's is marked.
    let elsewhere = "class=elsewhere";
    let html = served.page(&format!("/?project={c_id}"));
    assert!(html.contains("An agent waits"), "{html}");
    assert!(!html.contains(elsewhere), "{html}");
    assert!(
        html.contains("<span class=quiet>Nothing new</span>"),
        "{html}"
    );
    // No project here has a text item or a clash: neither has a row.
    assert!(
        !html.contains("card=texts") && !html.contains("card=clashes"),
        "{html}"
    );
    // c's new picture, no change measured: the top of it, 5/8 of its
    // width across and 15/32 down.
    assert!(
        html.contains(
            "&quot;x&quot;:0,&quot;y&quot;:0,&quot;width&quot;:40,&quot;height&quot;:30}"
        ),
        "{html}"
    );
    // a's next version, one card, listed with its place on the desk; the
    // view written once into the page for its script.
    let a_laid = desked(&served, &a_id);
    assert_eq!(a_laid["cards"][0]["key"], "directory:shots", "{a_laid}");
    let html = served.page(&format!("/?project={a_id}"));
    assert!(html.contains(elsewhere), "{html}");
    assert!(
        html.contains(&format!(
            "<a class=listed href=\"/?project={a_id}&amp;card=directory%3Ashots\">"
        )),
        "{html}"
    );
    assert!(
        html.contains("<script type=application/json id=laid>{"),
        "{html}"
    );
    assert!(html.contains("<script src=/desk.js></script>"), "{html}");

    let image = pictures(&desked(&served, &b_id))[0].clone();
    // a's: its new version beside the one passed.
    let a_shown = pictures(&a_laid);
    assert_eq!(a_shown[0]["baseline"]["seq"], 1, "{a_shown:?}");

    // Commented on, b's picture was looked at, and b leaves the inbox; the
    // switcher has it still.
    let judged = serde_json::json!([{"image": image["image"], "version": 1,
        "verdict": "needs_change", "comments": [
            {"geometry": {"shape": "point", "x": 1, "y": 1}, "text": "too dim"}]}]);
    submit_page(&image["version"]["batch"], judged);
    let listed = || inbox_of(&served)["inbox"].as_array().unwrap().clone();
    let order: Vec<String> = listed().iter().map(project_of).collect();
    assert_eq!(order, ["c", "a"]);
    assert_eq!(switcher(&served.json("/")), ["c", "a", "b"]);

    // a's and c's looked at and passed, c's in the review its agent waits
    // on: nothing waits, and each project opens still.
    for project in [&a_id, &c_id] {
        for image in pictures(&desked(&served, project)) {
            let seq = &image["version"]["seq"];
            let pass = serde_json::json!([{"image": image["image"], "version": seq, "verdict": "pass", "comments": []}]);
            submit_page(&image["version"]["batch"], pass);
            looked_at(&served, &image);
        }
    }
    let c_batch = &waiting["batch"];
    assert!(
        listed().is_empty(),
        "the awaited review of {c_batch} is the one submitted"
    );
    let home = served.json("/");
    assert_eq!(switcher(&home), ["a", "b", "c"], "by name: {home}");
    assert_eq!(home["open"]["project"], a_id, "{home}");
}

#[cfg(feature = "serve")]
#[test]
fn a_state_whose_picture_in_a_chosen_language_is_a_clash_shows_no_other_language_in_its_place() {
    let scratch = Scratch::new("apart");
    let name = unique("apart");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let local = |args: &[&str]| {
        let mut command = binary(&scratch, args);
        command.env_remove(SERVER);
        let (answer, code) = run(command);
        assert_eq!(code, 0, "{answer}");
        answer
    };
    let out = dir.join("out");
    // The state `menu` has no picture in Chinese, only in English and
    // Arabic, each in another language than the one chosen.
    // The screen `solo` is in no flow and has only a state whose chosen
    // language will clash while its Arabic picture is folded.
    let draw = |(chinese, arabic): (&str, &str), salt: &str| {
        let named = [
            ("zh/app-start.png", "app", "start", chinese),
            ("ar/app-start.png", "app", "start", "ar"),
            ("en/app-menu.png", "app", "menu", "en"),
            ("ar/app-menu.png", "app", "menu", arabic),
            ("zh/solo-only.png", "solo", "only", chinese),
            ("ar/solo-only.png", "solo", "only", "ar"),
        ];
        for (path, _, _, _) in named {
            write(&out, path, &png(4, 4, &format!("{name}-{path}-{salt}")));
        }
        let named =
            named.map(|(path, screen, state, language)| (path.to_owned(), screen, state, language));
        manifest(&out, &named);
        local(&["add", out.to_str().unwrap()])
    };
    let flows = serde_json::json!({"kind": "lightbox.flows", "version": 1, "flows": [
        {"name": "Use it", "description": "A person opens the app", "steps": [
            {"name": "Open", "description": "It starts", "screen": "app", "state": "start"},
            {"name": "Menu", "description": "Its menu opens", "screen": "app", "state": "menu"}]},
    ]});
    write(&dir, "lightbox.flows.json", flows.to_string().as_bytes());
    let added = draw(("zh-Hans", "ar"), "1");
    local(&["languages", "zh"]);
    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");
    let project = served.json(&format!("/?batch={}", added["batch"]))["open"]["project"].clone();
    // The paths shown on the cards, unfolded, and those apart as clashes.
    let laid = || {
        let desk = desked(&served, &project);
        let many = |value: &serde_json::Value| value.as_array().cloned().unwrap_or_default();
        let shown: Vec<String> = (many(&desk["cards"]).iter())
            .flat_map(|card| many(&card["steps"]))
            .flat_map(|step| many(&step["states"]))
            .flat_map(|state| many(&state["pictures"]))
            .map(|picture| picture["path"].as_str().unwrap().to_owned())
            .collect();
        let apart: Vec<String> = (many(&desk["clashes"]).iter())
            .map(|picture| picture["path"].as_str().unwrap().to_owned())
            .collect();
        (shown, apart)
    };
    let (zh, none) = (String::from("out/zh/app-start.png"), Vec::<String>::new());
    let (shown, apart) = laid();
    assert_eq!(apart, none);
    assert!(shown.contains(&zh), "{shown:?}");
    assert!(
        !shown.contains(&"out/ar/app-start.png".to_owned()),
        "{shown:?}"
    );

    // The Chinese picture rendered in another variant set is a clash, shown
    // apart: the Arabic one does not stand for the state in its place.
    // The Arabic picture of `menu`, which stood for it, rendered in another
    // variant set is a clash too, shown apart, but in a language not
    // chosen: `menu`'s English one stands for it in its place.
    let again = draw(("zh-Hant", "ar-SA"), "2");
    let outcomes: Vec<&serde_json::Value> = (again["images"].as_array().unwrap().iter())
        .map(|image| &image["outcome"])
        .collect();
    assert!(outcomes.contains(&&serde_json::json!("clash")), "{again}");
    let (shown, apart) = laid();
    assert_eq!(
        apart,
        [
            "out/ar/app-menu.png".to_owned(),
            zh,
            "out/zh/solo-only.png".to_owned()
        ]
    );
    assert!(!shown.iter().any(|path| path.contains("/ar/")), "{shown:?}");
    assert!(
        shown.contains(&"out/en/app-menu.png".to_owned()),
        "{shown:?}"
    );
    // The clashed flow step renders as a gap rather than an empty pictures: []
    // state, and the screen with only such a state emits no ghost card.
    let desk = desked(&served, &project);
    let cards = desk["cards"].as_array().unwrap();
    let flow = cards
        .iter()
        .find(|card| card["key"] == "flow:Use it")
        .expect("flow card");
    let open_step = &flow["steps"][0];
    assert_eq!(open_step["gap"], true, "{open_step}");
    assert_eq!(open_step["states"], serde_json::json!([]), "{open_step}");
    assert!(
        !cards.iter().any(|card| card["key"] == "screen:solo"),
        "no ghost screen card: {cards:?}"
    );
    let page = served.page(&format!("/?project={project}"));
    assert!(page.contains("Use it"), "{page}");
}

#[cfg(feature = "serve")]
#[test]
fn the_desk_shows_each_chosen_language_side_by_side_and_folds_the_others_until_all_are_chosen() {
    let scratch = Scratch::new("languages");
    let name = unique("languages");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    // In this test's own store: the choice is every project's of a store.
    let local = |args: &[&str]| {
        let mut command = binary(&scratch, args);
        command.env_remove(SERVER);
        run(command)
    };
    let out = dir.join("out");
    let mut named = Vec::new();
    let shots = [
        ("start", &["ar", "de", "en", "zh-Hans"][..]),
        ("list", &["ar", "en", "zh-Hans"][..]),
        ("legal", &["ar", "de"][..]),
    ];
    for (state, languages) in shots {
        for language in languages {
            let path = format!("{language}/app-{state}.png");
            write(&out, &path, &png(4, 4, &format!("{name}-{path}")));
            named.push((path, "app", state, *language));
        }
    }
    manifest(&out, &named);
    write(&out, "loose.png", &png(4, 4, &format!("{name}-loose")));
    let flows = serde_json::json!({"kind": "lightbox.flows", "version": 1, "flows": [
        {"name": "Use it", "description": "A person opens the app", "steps": [
            {"name": "Open", "description": "It starts", "screen": "app", "state": "start"}]},
    ]});
    write(&dir, "lightbox.flows.json", flows.to_string().as_bytes());
    let (added, code) = local(&["add", out.to_str().unwrap()]);
    assert_eq!(code, 0, "{added}");
    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");
    let batch = format!("/?batch={}", added["batch"]);
    let project = served.json(&batch)["open"]["project"].clone();
    let desk = format!("/?project={project}");

    // None chosen: every language, nothing folded.
    let (answer, code) = local(&["languages"]);
    assert_eq!(code, 0, "{answer}");
    let offered = serde_json::json!(["ar", "de", "en", "zh", "zh-Hans"]);
    assert_eq!(
        answer,
        serde_json::json!({"chosen": [], "offered": offered})
    );
    assert_eq!(pictures(&desked(&served, &project)).len(), 10);
    for page in [&batch, &desk] {
        let html = served.page(page);
        assert!(html.contains("Languages: all"), "{html}");
    }

    // Chosen on a page, as its script posts it: one change of the store.
    let (exported, _) = local(&["db", "export"]);
    let body = r#"{"command": "languages", "choose": ["zh", "en"]}"#;
    let (status, _, answer) = served.call("POST", "/api/languages", body);
    let answer: serde_json::Value = serde_json::from_slice(&answer).unwrap();
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["chosen"], serde_json::json!(["zh", "en"]));
    assert_eq!(local(&["languages"]).0, answer, "the command reads it");
    assert_eq!(local(&["languages", "zh", "en"]).0, answer);
    let cursor = exported["cursor"].as_str().unwrap();
    let (changes, _) = local(&["changes", "--since", cursor]);
    let changes = changes["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 1, "chosen again, no change: {changes:?}");
    assert_eq!(changes[0]["kind"], "settings");

    // A state in both shows both, the first chosen first; the others fold.
    let first = served.json(&batch)["open"]["cards"][0]["steps"][0]["states"][0].clone();
    let told = |state: &serde_json::Value, of: &str| -> Vec<String> {
        let pictures = state[of].as_array().unwrap().iter();
        pictures
            .map(|one| one["variant"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(told(&first, "pictures"), ["zh-Hans", "en"], "{first}");
    assert_eq!(told(&first, "folded"), ["ar", "de"], "{first}");
    assert!(served.page(&batch).contains("Languages: zh, en"));

    // The inbox: a picture in neither does not wait, but a state in neither
    // waits by one picture, and one that names no language stays.
    let waiting = |count: usize| {
        let page = desked(&served, &project);
        let images = pictures(&page);
        let mut paths: Vec<&str> = images
            .iter()
            .map(|image| image["path"].as_str().unwrap())
            .collect();
        paths.sort_unstable();
        let row = inbox_of(&served)["inbox"][0].clone();
        assert_eq!(row["alignment"]["never"], count, "nor counts: {row}");
        paths.into_iter().map(str::to_owned).collect::<Vec<_>>()
    };
    let legal = String::from("out/ar/app-legal.png");
    let mut both = vec![
        legal.clone(),
        "out/en/app-list.png".into(),
        "out/en/app-start.png".into(),
    ];
    both.extend([
        "out/loose.png".into(),
        "out/zh-Hans/app-list.png".into(),
        "out/zh-Hans/app-start.png".into(),
    ]);
    assert_eq!(waiting(6), both);
    let home = served.json(&desk);
    assert_eq!(home["languages"], answer, "every project's, chosen there");
    let html = served.page(&desk);
    assert!(html.contains("Languages: zh, en"), "{html}");
    let step = &home["open"]["cards"][0]["steps"][0]["states"][0];
    assert_eq!(told(step, "folded"), ["ar", "de"], "as a batch's: {step}");
    local(&["languages", "zh"]);
    let zh = vec![
        legal,
        "out/loose.png".into(),
        "out/zh-Hans/app-list.png".into(),
        "out/zh-Hans/app-start.png".into(),
    ];
    assert_eq!(
        waiting(4),
        zh,
        "with zh chosen no ar picture waits, and legal once"
    );
    local(&["languages", "zh", "en"]);

    // What is no language is refused and changes nothing; `--every` ends it.
    let (refused, code) = local(&["languages", "en", "<b>"]);
    assert_eq!(code, 2, "{refused}");
    assert_eq!(refused["faults"][0]["code"], "usage", "{refused}");
    assert_eq!(local(&["languages"]).0["chosen"][0], "zh");
    let (answer, _) = local(&["languages", "--every"]);
    assert_eq!(answer["chosen"], serde_json::json!([]), "{answer}");
    assert_eq!(pictures(&desked(&served, &project)).len(), 10);
}

#[cfg(feature = "serve")]
#[test]
fn the_desk_shows_the_width_and_appearance_chosen_wide_and_light_until_one_is() {
    let scratch = Scratch::new("display");
    let name = unique("display");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    // In this test's own store: the choice is the store's, for every project.
    let local = |args: &[&str]| {
        let mut command = binary(&scratch, args);
        command.env_remove(SERVER);
        run(command)
    };
    let step = |name: &str, state: &str| serde_json::json!({"name": name, "description": name, "screen": "app", "state": state});
    let flows = serde_json::json!({"kind": "lightbox.flows", "version": 1, "flows": [
        {"name": "Use it", "description": "A person opens the app",
         "steps": [step("Open", "start"), step("At night", "night"), step("On a tablet", "tablet")]}]});
    write(&dir, "lightbox.flows.json", flows.to_string().as_bytes());
    let out = dir.join("out");
    let four = [
        ("wide", "light"),
        ("wide", "dark"),
        ("narrow", "light"),
        ("narrow", "dark"),
    ];
    let mut images = serde_json::Map::new();
    let mut shot = |path: &str, state: &str, variants: serde_json::Value| {
        write(&out, path, &png(4, 4, &format!("{name}-{path}")));
        images.insert(
            path.to_owned(),
            serde_json::json!({"screen": "app", "state": state, "variants": variants}),
        );
    };
    // One state in all four, and zoomed in one; one only in the dark;
    // one whose width is no width of these.
    for (width, appearance) in four {
        shot(
            &format!("start-{width}-{appearance}.png"),
            "start",
            serde_json::json!({"width": width, "appearance": appearance}),
        );
    }
    shot(
        "start-large.png",
        "start",
        serde_json::json!({"width": "wide", "appearance": "light", "zoom": "large"}),
    );
    for width in ["wide", "narrow"] {
        shot(
            &format!("night-{width}.png"),
            "night",
            serde_json::json!({"width": width, "appearance": "dark"}),
        );
    }
    shot("tablet.png", "tablet", serde_json::json!({"width": "desk"}));
    let manifest = serde_json::json!({"kind": "lightbox.manifest", "version": 1, "images": images});
    write(&out, "lightbox.json", manifest.to_string().as_bytes());
    let (added, code) = local(&["add", out.to_str().unwrap()]);
    assert_eq!(code, 0, "{added}");
    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");
    let project = served.json("/")["open"]["project"].clone();
    // Each step's pictures on the desk at `address`, and its mark.
    let shown = |address: &str| -> Vec<(Vec<String>, Option<String>)> {
        let view = served.json(address);
        let steps = view["open"]["cards"][0]["steps"].clone();
        (steps.as_array().unwrap().iter())
            .map(|step| {
                let state = &step["states"][0];
                let pictures = state["pictures"].as_array().unwrap().iter();
                let file = |picture: &serde_json::Value| {
                    let path = picture["path"].as_str().unwrap();
                    path.trim_start_matches("out/").to_owned()
                };
                let only = state["only"].as_str().map(str::to_owned);
                (pictures.map(file).collect(), only)
            })
            .collect()
    };
    let step = |files: &[&str], only: Option<&str>| {
        let files: Vec<String> = files.iter().map(|&file| file.into()).collect();
        (files, only.map(str::to_owned))
    };
    let waiting = || local(&["inbox"]).0["inbox"][0]["alignment"]["never"].clone();

    // None chosen: wide and light. The state only in the dark shows, marked,
    // at the width chosen; what names another width always does.
    let chosen = |width: &str, appearance: &str| serde_json::json!({"width": width, "appearance": appearance, "theme": "system", "language": "en"});
    assert_eq!(local(&["display"]), (chosen("wide", "light"), 0));
    assert_eq!(served.json("/")["display"], chosen("wide", "light"));
    let wide = [
        step(&["start-wide-light.png", "start-large.png"], None),
        step(&["night-wide.png"], Some("dark")),
        step(&["tablet.png"], None),
    ];
    assert_eq!(shown("/"), wide);
    assert_eq!(waiting(), 4);
    // What is left to tell its pictures apart names neither.
    let start = served.json("/")["open"]["cards"][0]["steps"][0]["states"][0].clone();
    let told = |at: usize| start["pictures"][at]["variant"].clone();
    assert_eq!((told(0), told(1)), ("".into(), "large".into()), "{start}");
    let tablet = served.json("/")["open"]["cards"][0]["steps"][2]["states"][0].clone();
    assert_eq!(tablet["pictures"][0]["variant"], "desk");

    // Looked at so, its other pictures wait once they are chosen; its card is
    // still laid.
    let images = pictures(&served.json("/")["open"]);
    assert_eq!(images.len(), 4, "{images:?}");
    for image in &images {
        looked_at(&served, image);
    }
    assert!(waiting().is_null(), "nothing to look at");
    assert_eq!(shown("/"), wide, "nothing new, it is listed still");

    // Chosen on the desk, as its script posts it, one at a time: one change
    // of the store, and what the command reads.
    let (exported, _) = local(&["db", "export"]);
    let body = r#"{"command": "display", "width": "narrow"}"#;
    let (status, _, answer) = served.call("POST", "/api/display", body);
    let answer: serde_json::Value = serde_json::from_slice(&answer).unwrap();
    assert_eq!((status, &answer), (200, &chosen("narrow", "light")));
    assert_eq!(local(&["display"]).0, answer);
    assert_eq!(local(&["display", "--width", "narrow"]).0, answer);
    let cursor = exported["cursor"].as_str().unwrap();
    let (changes, _) = local(&["changes", "--since", cursor]);
    let changes = changes["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 1, "chosen again, no change: {changes:?}");
    assert_eq!(changes[0]["to"]["width"], "narrow", "{changes:?}");
    let narrow = [
        step(&["start-narrow-light.png"], None),
        step(&["night-narrow.png"], Some("dark")),
        step(&["tablet.png"], None),
    ];
    assert_eq!(shown("/"), narrow);
    assert_eq!(waiting(), 2, "the tablet's was looked at");
    let html = served.page(&format!("/?project={project}"));
    for pressed in [
        "name=width value=narrow aria-pressed=true>Narrow<",
        "name=width value=wide aria-pressed=false>Wide<",
        "name=appearance value=light aria-pressed=true>Light<",
        "name=appearance value=dark aria-pressed=false>Dark<",
    ] {
        assert!(html.contains(pressed), "{html}");
    }
    local(&["display", "--appearance", "dark"]);
    let dark = [
        step(&["start-narrow-dark.png"], None),
        step(&["night-narrow.png"], None),
        step(&["tablet.png"], None),
    ];
    assert_eq!(shown("/"), dark);

    // Another value is refused, and changes nothing; the languages stay.
    let (refused, code) = local(&["display", "--width", "desk"]);
    assert_eq!(code, 2, "{refused}");
    assert_eq!(local(&["display"]).0, chosen("narrow", "dark"));
    local(&["languages", "en"]);
    assert_eq!(local(&["display"]).0, chosen("narrow", "dark"));
}

#[cfg(feature = "serve")]
#[test]
fn the_desk_s_own_words_are_in_the_language_chosen_and_it_is_in_the_theme_chosen_the_systems_until_one_is()
 {
    let scratch = Scratch::new("language");
    let name = unique("language");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    // In this test's own store: the choice is the store's, for every project.
    let local = |args: &[&str]| {
        let mut command = binary(&scratch, args);
        command.env_remove(SERVER);
        run(command)
    };
    write(&dir, "out/Wide.png", &png(4, 4, &name));
    let (added, code) = local(&["add", dir.join("out").to_str().unwrap()]);
    assert_eq!(code, 0, "{added}");
    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");
    let page = || served.page("/?project=first");

    // None chosen: English, the button turning to the other.
    let chosen = |language: &str| serde_json::json!({"width": "wide", "appearance": "light", "theme": "system", "language": language});
    assert_eq!(local(&["display"]), (chosen("en"), 0));
    let html = page();
    for said in [
        "<html lang=en ",
        "class=language value=zh lang=zh-Hans>中文<",
        "Never looked at",
        "data-theme=system",
        "<button type=button class=theme",
    ] {
        assert!(html.contains(said), "{said}: {html}");
    }

    // Chosen on the desk, as its script posts it: one change of the store,
    // and what the command reads.
    let (exported, _) = local(&["db", "export"]);
    let body = r#"{"command": "display", "language": "zh"}"#;
    let (status, _, answer) = served.call("POST", "/api/display", body);
    let answer: serde_json::Value = serde_json::from_slice(&answer).unwrap();
    assert_eq!((status, &answer), (200, &chosen("zh")));
    assert_eq!(local(&["display", "--language", "zh"]).0, answer);
    let cursor = exported["cursor"].as_str().unwrap();
    let (changes, _) = local(&["changes", "--since", cursor]);
    let changes = changes["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 1, "chosen again, no change: {changes:?}");
    assert_eq!(changes[0]["to"]["desk_language"], "zh", "{changes:?}");
    let html = page();
    for said in [
        "<html lang=zh-Hans ",
        "class=language value=en lang=en>English<",
        "从未看过",
    ] {
        assert!(html.contains(said), "{said}: {html}");
    }
    assert!(!html.contains("> Never looked at <"), "{html}");

    // The pictures' languages stay, and another value is refused.
    assert_eq!(local(&["languages"]).0["chosen"], serde_json::json!([]));
    let (refused, code) = local(&["display", "--language", "ja"]);
    assert_eq!(code, 2, "{refused}");
    assert_eq!(local(&["display"]).0, chosen("zh"));

    // The theme chosen on the desk, as its script posts it: the pictures'
    // own appearance stays.
    let body = r#"{"command": "display", "theme": "dark"}"#;
    let (status, _, answer) = served.call("POST", "/api/display", body);
    let answer: serde_json::Value = serde_json::from_slice(&answer).unwrap();
    let dark = serde_json::json!({"width": "wide", "appearance": "light", "theme": "dark", "language": "zh"});
    assert_eq!((status, &answer), (200, &dark));
    assert_eq!(local(&["display"]), (dark.clone(), 0));
    assert!(page().contains("data-theme=dark"));

    // Another theme is refused, and changes nothing; the pictures' choice
    // leaves the theme, and the system's is had again.
    let (refused, code) = local(&["display", "--theme", "sepia"]);
    assert_eq!(code, 2, "{refused}");
    local(&["display", "--appearance", "dark"]);
    assert!(page().contains("data-theme=dark"));
    let (answer, _) = local(&["display", "--theme", "system"]);
    assert_eq!(answer["theme"], "system", "{answer}");
    assert!(page().contains("data-theme=system"));
}

#[cfg(feature = "serve")]
#[test]
fn a_text_item_waits_in_the_inbox_and_its_accept_and_ignore_go_back_as_feedback() {
    let scratch = Scratch::new("text");
    let name = unique("text");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let project = origin.trim_start_matches("https://").to_owned();
    let dir = repo(&scratch, "repo", Some(&origin));
    let bin = tracker(
        &scratch,
        &serde_json::json!([{"name": "shots", "path": dir, "base": "main"}]),
    );
    let with_tracker = format!("{}:/usr/bin:/bin", bin.display());
    let local = |args: &[&str]| {
        let mut command = binary(&scratch, args);
        command
            .env_remove(SERVER)
            .env("PATH", &with_tracker)
            .current_dir(&dir);
        command
    };
    let ran = |args: &[&str]| {
        let (answer, code) = run(local(args));
        assert_eq!(code, 0, "{args:?}: {answer}");
        answer
    };
    let shot = write(&dir, "shots/export.png", &png(4, 3, &name));
    let added = ran(&["add", shot.to_str().unwrap()]);
    assert_eq!(added["images"][0]["version"], 1, "{added}");

    // Added from inside the worktree: one about the picture, one not.
    let about = ran(&[
        "add-text",
        "--title",
        "The export says how many meals it holds",
        "--body",
        "Flow *Export*, step 2:\nthe count is missing.",
        "--image",
        "shots/export.png",
        "--version",
        "1",
        "--submitter",
        "trot-cli",
    ]);
    assert_eq!(about["project"], project.as_str(), "{about}");
    let plain = ran(&["add-text", "--title", "A meal can be renamed"]);
    let (about_id, plain_id) = (about["text"].clone(), plain["text"].clone());
    assert_ne!(about_id, plain_id);

    // Refused: a title of two lines, a version the project lacks.
    let (refused, code) = run(local(&["add-text", "--title", "one\ntwo"]));
    assert_eq!(
        (code, &refused["faults"][0]["code"]),
        (1, &"bad_text".into()),
        "{refused}"
    );
    let missing = [
        "add-text",
        "--title",
        "x",
        "--image",
        "shots/export.png",
        "--version",
        "9",
    ];
    let (refused, code) = run(local(&missing));
    assert_eq!(
        (code, &refused["faults"][0]["code"]),
        (1, &"not_found".into()),
        "{refused}"
    );

    // The inbox counts both beside the picture.
    let entry = |inbox: &serde_json::Value| {
        let entries = inbox["inbox"].as_array().unwrap();
        entries
            .iter()
            .find(|entry| entry["project"] == project.as_str())
            .cloned()
    };
    let inboxed = entry(&ran(&["inbox"])).expect("the project waits");
    assert_eq!(inboxed["pending"], serde_json::json!({"text": 2}));
    assert!(inboxed["since"].is_i64(), "{inboxed}");
    assert_eq!(inboxed["alignment"]["never"], 1, "{inboxed}");

    // On the desk one row for both, before the cards, and each to read and
    // judge there.
    let served = Served::spawn(local(&["serve", "--port", "0"])).expect("it serves");
    let shown = desked(&served, &inboxed["id"]);
    let texts = shown["texts"].as_array().unwrap();
    assert_eq!(texts.len(), 2, "{shown}");
    assert_eq!(texts[0]["image"]["path"], "shots/export.png", "{shown}");
    assert_eq!(texts[0]["image"]["seq"], 1, "{shown}");
    assert_eq!(texts[0]["submitter"], "trot-cli", "{shown}");
    let html = served.page(&format!("/?project={}", inboxed["id"]));
    assert!(
        html.contains("<span class=news>2 text items</span>"),
        "{html}"
    );
    let row = format!(
        "<a class=listed href=\"/?project={}&amp;card=texts\"><span class=\"told many\">2</span>",
        inboxed["id"]
    );
    let at = html.find(&row).unwrap_or_else(|| panic!("{row}: {html}"));
    assert!(at < html.find("card=directory").unwrap(), "{html}");
    assert!(
        html.contains("<b class=name>Text to agree on</b>"),
        "{html}"
    );
    let judged = || served.json(&format!("/projects/{}/judged", inboxed["id"]))["texts"].clone();
    assert_eq!(judged(), serde_json::json!([]), "none judged yet");
    assert!(shown["judged"].is_null(), "none is left out: {shown}");
    assert_eq!(served.call("GET", "/api/projects/0/judged", "").0, 404);

    // Judged on the page: an ignore needs a note.
    let submit_texts = |texts: serde_json::Value| {
        let review =
            serde_json::json!({"batch": null, "summary": "", "images": [], "texts": texts});
        let body = serde_json::json!({"command": "submit", "review": review}).to_string();
        let (status, _, answer) = served.call("POST", "/api/submit", &body);
        (
            status,
            serde_json::from_slice::<serde_json::Value>(&answer).unwrap(),
        )
    };
    let (status, refused) = submit_texts(serde_json::json!([
        {"text": plain_id, "verdict": "ignore", "note": ""},
    ]));
    assert_eq!(
        (status, &refused["faults"][0]["code"]),
        (400, &"bad_review".into()),
        "{refused}"
    );
    let (status, submitted) = submit_texts(serde_json::json!([
        {"text": about_id, "verdict": "accept"},
        {"text": plain_id, "verdict": "ignore", "note": "renaming is not planned"},
    ]));
    assert_eq!(status, 200, "{submitted}");
    let review = submitted["review"].clone();
    let delivered = serde_json::json!({"state": "delivered", "joined": false, "issue": "shots#41"});
    assert_eq!(submitted["delivery"], delivered, "{submitted}");
    let body = std::fs::read_to_string(scratch.0.join("body-1")).unwrap();
    assert!(
        body.contains(&format!("`lightbox feedback {review}`")),
        "{body}"
    );
    assert!(body.contains("`lightbox done --text <text>"), "{body}");
    let (status, again) =
        submit_texts(serde_json::json!([{"text": about_id, "verdict": "ignore", "note": "no"}]));
    assert_eq!(
        (status, &again["faults"][0]["code"]),
        (400, &"bad_review".into()),
        "{again}"
    );

    // Judged, neither waits; the desk counts both, and reads each verdict once asked.
    assert!(entry(&ran(&["inbox"])).is_none_or(|entry| entry["pending"]["text"] == 0));
    assert_eq!(desked(&served, &inboxed["id"])["judged"], 2);
    let listed = judged();
    let verdicts: Vec<(&serde_json::Value, &serde_json::Value)> = listed
        .as_array()
        .unwrap()
        .iter()
        .map(|text| (&text["verdict"], &text["note"]))
        .collect();
    let (accept, ignore) = ("accept".into(), "ignore".into());
    let (empty, why) = ("".into(), "renaming is not planned".into());
    assert_eq!(
        verdicts,
        [(&ignore, &why), (&accept, &empty)],
        "the latest first: {listed}"
    );

    // `feedback` prints each verdict once; `done --text` closes it.
    let review_arg = review.to_string();
    let feedback = ran(&["feedback", &review_arg]);
    let expected = serde_json::json!([
        {"text": about_id, "review": review, "project": project, "verdict": "accept", "note": "",
         "title": "The export says how many meals it holds"},
        {"text": plain_id, "review": review, "project": project, "verdict": "ignore",
         "note": "renaming is not planned", "title": "A meal can be renamed"},
    ]);
    assert_eq!(feedback["texts"], expected, "{feedback}");
    let again = ran(&["feedback", &review_arg]);
    assert_eq!(again["texts"], serde_json::json!([]), "{again}");
    let about_arg = about_id.to_string();
    let done = ran(&[
        "done",
        "--text",
        &about_arg,
        "--note",
        "a test holds it now",
    ]);
    let marked =
        serde_json::json!({"text": about_id, "state": "done", "note": "a test holds it now"});
    assert_eq!(done, marked);
    let (refused, code) = run(local(&["done", "--text", "999999"]));
    assert_eq!(
        (code, &refused["faults"][0]["code"]),
        (1, &"not_found".into()),
        "{refused}"
    );
}

#[cfg(feature = "serve")]
#[test]
fn a_review_s_receipt_shows_what_was_stored_and_filed_and_marks_nothing_read() {
    let scratch = Scratch::new("receipt");
    let name = unique("receipt");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let bin = tracker(
        &scratch,
        &serde_json::json!([{"name": "shots", "path": dir, "base": "main"}]),
    );
    let with_tracker = format!("{}:/usr/bin:/bin", bin.display());
    let ran = |args: &[&str]| {
        let mut command = binary(&scratch, args);
        command.env_remove(SERVER).env("PATH", &with_tracker);
        let (answer, code) = run({
            command.current_dir(&dir);
            command
        });
        assert_eq!(code, 0, "{args:?}: {answer}");
        answer
    };
    write(&dir, "shots/a.png", &png(40, 30, &name));
    write(&dir, "shots/b.png", &png(50, 20, &name));
    let batch = ran(&["add", "shots"])["batch"].clone();
    let text = ran(&["add-text", "--title", "A meal can be renamed"])["text"].clone();
    let served = Served::spawn({
        let mut serve = binary(&scratch, &["serve", "--port", "0"]);
        serve.env_remove(SERVER).env("PATH", &with_tracker);
        serve
    })
    .expect("it serves");
    let shown = pictures(&batch_on(&served, &batch));
    let image = |at: usize| shown[at]["image"].clone();
    let post = |path: &str, request: serde_json::Value| {
        let (status, _, answer) = served.call("POST", path, &request.to_string());
        let answer: serde_json::Value = serde_json::from_slice(&answer).unwrap();
        assert_eq!(status, 200, "{answer}");
        answer
    };
    let region = serde_json::json!({"shape": "region", "x": 2, "y": 3, "width": 10, "height": 5});
    let point = serde_json::json!({"shape": "point", "x": 7, "y": 8});
    let review = serde_json::json!({"batch": batch, "summary": "Nearly <there>", "images": [
        {"image": image(0), "version": 1, "verdict": "needs_change", "comments": [
            {"geometry": region, "text": "too tight"}, {"geometry": point, "text": "clipped"},
        ]},
        {"image": image(1), "version": 1, "verdict": "pass", "comments": []},
    ], "texts": [{"text": text, "verdict": "ignore", "note": "it never could"}]});
    let submit = serde_json::json!({"command": "submit", "review": review});
    let submitted = post("/api/submit", submit.clone());
    let path = format!("/reviews/{}", submitted["review"]);
    let drawn = |review: &serde_json::Value| format!("/receipts/{}", review["review"]);

    // What was stored, and the issue's title and body as the tracker got
    // them.
    let receipt = served.json(&path);
    let filed = std::fs::read_to_string(scratch.0.join("issues")).unwrap();
    let title = receipt["filed"]["title"].as_str().unwrap();
    assert_eq!(
        filed.trim(),
        format!("issue add shots {title} --body-file -")
    );
    let body = std::fs::read_to_string(scratch.0.join("body-1")).unwrap();
    assert_eq!(receipt["filed"]["body"], body.as_str(), "{receipt}");
    assert_eq!(receipt["delivery"]["issue"], "shots#41", "{receipt}");
    assert_eq!(receipt["batch"], batch, "{receipt}");
    assert_eq!(receipt["summary"], "Nearly <there>", "{receipt}");
    let images = receipt["images"].as_array().unwrap();
    assert_eq!(images.len(), 2, "{receipt}");
    assert_eq!(images[0]["path"], "shots/a.png", "{receipt}");
    assert_eq!(images[0]["verdict"], "needs_change", "{receipt}");
    assert_eq!(images[0]["width"], 40, "{receipt}");
    assert_eq!(images[0]["comments"][0]["geometry"], region, "{receipt}");
    assert_eq!(images[0]["comments"][1]["text"], "clipped", "{receipt}");
    assert_eq!(images[1]["verdict"], "pass", "{receipt}");
    assert_eq!(images[1]["comments"], serde_json::json!([]), "{receipt}");
    let judged = &receipt["texts"][0];
    assert_eq!(judged["title"], "A meal can be renamed", "{receipt}");
    assert_eq!(judged["verdict"], "ignore", "{receipt}");
    assert_eq!(judged["note"], "it never could", "{receipt}");

    // What the desk lays over itself draws the same.
    let html = served.page(&drawn(&submitted));
    for part in [
        "shots#41",
        "Nearly &lt;there&gt;",
        "too tight",
        "clipped",
        "shots/b.png",
        "A meal can be renamed",
        "it never could",
        "lightbox feedback",
    ] {
        assert!(html.contains(part), "{part}: {html}");
    }
    // Each picture's verdict, in the desk's words, over its path.
    for (path, class, said) in [
        ("shots/a.png", "needs_change", "Needs change"),
        ("shots/b.png", "pass", "Passed"),
    ] {
        let judged =
            format!("<span class=\"badge {class}\">{said}</span> </h4><p class=path>{path}</p>");
        assert!(html.contains(&judged), "{judged}: {html}");
    }

    // Read twice, as the page and as JSON, it marked nothing read: only
    // `feedback` does.
    let states = |receipt: &serde_json::Value| {
        let comments = receipt["images"][0]["comments"].as_array().unwrap();
        let mut states = vec![receipt["summary_state"].clone(), judged_state(receipt)];
        states.extend(comments.iter().map(|comment| comment["state"].clone()));
        states
    };
    fn judged_state(receipt: &serde_json::Value) -> serde_json::Value {
        receipt["texts"][0]["state"].clone()
    }
    assert_eq!(states(&served.json(&path)), ["unread"; 4]);
    let feedback = ran(&["feedback", &submitted["review"].to_string()]);
    assert_eq!(feedback["feedback"].as_array().unwrap().len(), 2);
    assert_eq!(states(&served.json(&path)), ["read"; 4]);

    // Each marked done, with the agent's note.
    let first = submitted["comments"][0].to_string();
    ran(&["done", &first, "--note", "widened it"]);
    let id = submitted["review"].to_string();
    ran(&["done", "--summary", &id, "--note", "all but one"]);
    ran(&["done", "--text", &text.to_string(), "--note", "dropped it"]);
    assert_eq!(
        states(&served.json(&path)),
        ["done", "done", "done", "read"]
    );
    let html = served.page(&drawn(&submitted));
    for note in ["widened it", "all but one", "dropped it"] {
        assert!(html.contains(&format!("Agent: {note}")), "{note}: {html}");
    }

    // One joined to that issue: which, that it is under way, and the comment
    // as the tracker got it, no issue filed.
    let mut alone = submit;
    alone["review"]["texts"] = serde_json::json!([]);
    alone["review"]["batch"] = serde_json::Value::Null;
    let joined = post("/api/submit", alone.clone());
    let receipt = served.json(&format!("/reviews/{}", joined["review"]));
    assert_eq!(receipt["delivery"], joined["delivery"], "{receipt}");
    assert!(receipt.get("filed").is_none(), "{receipt}");
    let comment = receipt["comment"].as_str().unwrap().trim_end();
    assert_eq!(remarks(&scratch, 41)[0].trim_end(), comment);
    let first = served.page(&drawn(&submitted));
    let html = served.page(&drawn(&joined));
    assert!(
        first.contains("Filed as a new issue") && !first.contains("Joined to an issue"),
        "{first}"
    );
    assert!(
        html.contains("Joined to an issue</span>")
            && html.contains("<b class=issue>shots#41</b> being worked on")
            && !html.contains("Filed as a new issue"),
        "{html}"
    );

    // One not delivered: why, the button that delivers it again, and no
    // issue.
    stand(&scratch, 41, "closed");
    std::fs::write(scratch.0.join("fail"), "").unwrap();
    let failed = post("/api/submit", alone);
    let path = format!("/reviews/{}", failed["review"]);
    let receipt = served.json(&path);
    assert_eq!(receipt["delivery"], failed["delivery"], "{receipt}");
    assert!(receipt.get("filed").is_none(), "{receipt}");
    assert!(receipt["batch"].is_null(), "{receipt}");
    let html = served.page(&drawn(&failed));
    assert!(html.contains("the daemon is not running"), "{html}");
    assert!(
        html.contains(&format!("class=deliver data-review={}", failed["review"])),
        "{html}"
    );

    // No review, or one not submitted: nothing there.
    for none in [
        "/api/reviews/999999",
        "/api/reviews/x",
        "/receipts/999999",
        "/receipts/x",
    ] {
        assert_eq!(served.call("GET", none, "").0, 404, "{none}");
    }
}

/// Project `id` as the desk lays it, open.
#[cfg(feature = "serve")]
fn desked(served: &Served, id: &serde_json::Value) -> serde_json::Value {
    let open = served.json(&format!("/?project={id}"))["open"].clone();
    assert_eq!(open["project"], *id, "{open}");
    open
}

/// All of `batch` as the desk shows it.
#[cfg(feature = "serve")]
fn batch_on(served: &Served, batch: &serde_json::Value) -> serde_json::Value {
    served.json(&format!("/?batch={batch}&all=1"))["open"].clone()
}

/// The person looks at `picture`, one of [`pictures`], at the version it
/// shows, as the desk says they did.
#[cfg(feature = "serve")]
fn looked_at(served: &Served, picture: &serde_json::Value) {
    let request = serde_json::json!({
        "command": "look", "image": picture["image"], "version": picture["version"]["seq"],
    });
    let (status, _, answer) = served.call("POST", "/api/look", &request.to_string());
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&answer));
}

/// What `lightbox inbox` answers of the store `served` serves.
#[cfg(feature = "serve")]
fn inbox_of(served: &Served) -> serde_json::Value {
    let (status, _, answer) = served.call("POST", "/inbox", r#"{"command": "inbox"}"#);
    assert_eq!(status, 200);
    serde_json::from_slice(&answer).expect("inbox's shape")
}

/// Each picture of a project as the desk lays it (`desked`), once: those not
/// folded away, and its clashes.
#[cfg(feature = "serve")]
fn pictures(desked: &serde_json::Value) -> Vec<serde_json::Value> {
    let many = |value: &serde_json::Value| value.as_array().cloned().unwrap_or_default();
    let states = (many(&desked["cards"]).iter())
        .flat_map(|card| many(&card["steps"]))
        .flat_map(|step| many(&step["states"]))
        .collect::<Vec<_>>();
    let mut pictures: Vec<serde_json::Value> = (states.iter())
        .flat_map(|state| many(&state["pictures"]))
        .chain(many(&desked["clashes"]))
        .collect();
    let mut seen = std::collections::BTreeSet::new();
    pictures.retain(|picture| seen.insert(picture["image"].as_i64().unwrap()));
    pictures
}

#[cfg(feature = "serve")]
#[test]
fn the_desk_is_one_card_per_flow_each_state_on_one_and_the_inbox_counts_the_pictures() {
    let scratch = Scratch::new("cards");
    let name = unique("cards");
    let local = |args: &[&str]| {
        let mut command = binary(&scratch, args);
        command.env_remove(SERVER);
        run(command)
    };
    let add = |dir: &Path| {
        let (added, code) = local(&["add", dir.to_str().unwrap()]);
        assert_eq!(code, 0, "{added}");
        added
    };
    // Project a: three flows, a state off a flow's main line, a screen in
    // no flow, and a picture no manifest names.
    let a = repo(
        &scratch,
        "a",
        Some(&format!("https://example.test/lightbox-tests/{name}-a")),
    );
    let step = |name: &str, screen: &str, state: &str| serde_json::json!({"name": name, "description": format!("{name}, described"), "screen": screen, "state": state});
    let flows = serde_json::json!({"kind": "lightbox.flows", "version": 1, "flows": [
        {"name": "Search photos", "description": "A person finds a photo", "steps": [
            step("No query yet", "search", "empty"),
            step("Results", "search", "results"),
            step("By name and time", "search", "by-name")]},
        {"name": "Settle", "description": "A person sets an alert", "steps": [
            step("Settings", "settings", "default"),
            step("Alert on", "alerts", "on")]},
        {"name": "About it", "description": "A person reads of it", "steps": [
            step("About", "about", "main")]},
    ]});
    write(&a, "lightbox.flows.json", flows.to_string().as_bytes());
    let out = a.join("out");
    let mut named = Vec::new();
    for (screen, state) in [
        ("search", "empty"),
        ("search", "results"),
        ("search", "by-name"),
        ("search", "error"),
        ("about", "main"),
        ("help", "faq"),
        ("settings", "default"),
        ("alerts", "on"),
    ] {
        let path = format!("{screen}-{state}.png");
        write(&out, &path, &png(4, 8, &format!("{name}-{path}")));
        named.push((path, screen, state, "en"));
    }
    manifest(&out, &named);
    write(&out, "icons/icon.png", &png(4, 4, &format!("{name}-icon")));
    add(&a);
    // Project b declares no flows: a card per screen.
    let b = repo(
        &scratch,
        "b",
        Some(&format!("https://example.test/lightbox-tests/{name}-b")),
    );
    let shots = b.join("shots");
    let mut named = Vec::new();
    for (screen, state) in [("list", "one"), ("list", "many"), ("detail", "open")] {
        let path = format!("{screen}-{state}.png");
        write(&shots, &path, &png(4, 8, &format!("{name}-b-{path}")));
        named.push((path, screen, state, "en"));
    }
    manifest(&shots, &named);
    add(&shots);

    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");
    let (inbox, code) = local(&["inbox"]);
    assert_eq!(code, 0, "{inbox}");
    let entry = |repo: &str| {
        let origin = format!("https://example.test/lightbox-tests/{name}-{repo}");
        inboxed(&inbox, &origin)
            .pop()
            .unwrap_or_else(|| panic!("{repo}: {inbox}"))
    };
    let (a_entry, b_entry) = (entry("a"), entry("b"));
    for (entry, listed) in [(&a_entry, 5), (&b_entry, 2)] {
        let html = served.page(&format!("/?project={}", entry["id"]));
        assert_eq!(html.matches("<a class=listed ").count(), listed, "{html}");
    }

    // a: its flows in the file's order; then the screen in no flow; then
    // the folder.
    let page = desked(&served, &a_entry["id"]);
    let cards = page["cards"].as_array().unwrap();
    let keys = |page: &serde_json::Value| -> Vec<String> {
        (page["cards"].as_array().unwrap().iter())
            .map(|card| card["key"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(
        keys(&page),
        [
            "flow:Search photos",
            "flow:Settle",
            "flow:About it",
            "screen:help",
            "directory:out/icons"
        ],
        "{page}"
    );

    // Each state on exactly one card: a step on its flow's, the others
    // under a step, on their screen's, or in their folder's.
    type Steps<'a> = Vec<(&'a str, Vec<&'a str>)>;
    let states: Vec<Steps<'_>> = (cards.iter())
        .map(|card| {
            (card["steps"].as_array().unwrap().iter())
                .map(|step| {
                    let states = step["states"].as_array().unwrap().iter();
                    let states = states.map(|state| state["state"].as_str().unwrap());
                    (step["name"].as_str().unwrap(), states.collect())
                })
                .collect()
        })
        .collect();
    let expected = [
        vec![
            ("No query yet", vec!["Empty", "Error"]),
            ("Results", vec!["Results"]),
            ("By name and time", vec!["By name"]),
        ],
        vec![("Settings", vec!["Default"]), ("Alert on", vec!["On"])],
        vec![("About", vec!["Main"])],
        vec![("Faq", vec!["Faq"])],
        vec![("icon.png", vec!["icon.png"])],
    ];
    assert_eq!(states, expected, "{page}");
    // Each picture, never looked at.
    let counted = serde_json::json!({"acted": 0, "changed": 0, "never": 9});
    assert_eq!(a_entry["alignment"], counted, "{a_entry}");

    // b: one card per screen, by name.
    let page = desked(&served, &b_entry["id"]);
    assert_eq!(keys(&page), ["screen:detail", "screen:list"], "{page}");
}

#[cfg(feature = "serve")]
#[test]
fn a_look_is_counted_once_in_half_an_hour_for_its_image_alone_and_is_a_change_of_the_store() {
    let scratch = Scratch::new("looks");
    let name = unique("looks");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let local = |args: &[&str]| {
        let mut command = binary(&scratch, args);
        command.env_remove(SERVER);
        run(command)
    };
    let shots = dir.join("shots");
    for (file, round) in [("a.png", "1"), ("b.png", "1"), ("a.png", "2")] {
        write(&shots, file, &png(4, 3, &format!("{name}{file}{round}")));
        let (added, code) = local(&["add", shots.to_str().unwrap()]);
        assert_eq!(code, 0, "{added}");
    }
    let (exported, _) = local(&["db", "export"]);
    let images = exported["tables"]["images"].as_array().unwrap();
    let a = images.iter().find(|one| one["path"] == "shots/a.png");
    let a = a.unwrap()["id"].to_string();
    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");
    // As the desk's script posts it, at its own time.
    let look = |version: i64, at: i64| {
        let image: i64 = a.parse().unwrap();
        let body =
            serde_json::json!({"command": "look", "image": image, "version": version, "at": at});
        let (status, _, answer) = served.call("POST", "/api/look", &body.to_string());
        let answer: serde_json::Value = serde_json::from_slice(&answer).unwrap();
        (status, answer)
    };
    let (status, first) = look(1, 1_000_000);
    assert_eq!((status, &first["looks"]), (200, &1.into()), "{first}");
    let (_, second) = look(2, 1_000_600);
    assert_eq!(second["looks"], 1, "ten minutes later: {second}");
    let help = Command::new(BINARY).args(["look", "--help"]).output();
    let help = String::from_utf8(help.unwrap().stdout).unwrap();
    assert!(help.contains("A look within 30 minutes of"), "{help}");
    let (exported, _) = local(&["db", "export"]);
    let rows = exported["tables"]["looks"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "a's alone: {rows:?}");
    assert_eq!(rows[0]["count"], 1, "{rows:?}");
    let versions = exported["tables"]["versions"].as_array().unwrap();
    let of = |row: &&serde_json::Value| row["id"] == rows[0]["version"];
    assert_eq!(versions.iter().find(of).unwrap()["seq"], 2, "{rows:?}");
    let cursor = exported["cursor"].as_str().unwrap();

    // By the command too, 31 minutes after the one counted; a time still to
    // come is now.
    let (third, code) = local(&["look", &a, "--version", "2", "--at", "1001860"]);
    assert_eq!((code, &third["looks"]), (0, &2.into()), "{third}");
    let (now, _) = local(&["look", &a, "--version", "2", "--at", "99999999999"]);
    assert_eq!(now["looks"], 3, "{now}");
    let (again, _) = local(&["look", &a, "--version", "2"]);
    assert_eq!(again["looks"], 3, "{again}");
    let (changes, _) = local(&["changes", "--since", cursor]);
    let changes = changes["changes"].as_array().unwrap();
    assert_eq!(changes[0]["kind"], "look", "{changes:?}");
    assert_eq!(
        (&changes[0]["from"]["count"], &changes[0]["to"]["count"]),
        (&1.into(), &2.into()),
        "{changes:?}"
    );

    // A version the store does not hold.
    let (refused, code) = local(&["look", &a, "--version", "9"]);
    assert_eq!(code, 1, "{refused}");
    assert_eq!(refused["faults"][0]["code"], "not_found", "{refused}");
}

#[cfg(feature = "serve")]
#[test]
fn a_picture_s_alignment_follows_its_looks_its_comments_and_what_landed() {
    let scratch = Scratch::new("aligned");
    let name = unique("aligned");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let checkouts = serde_json::json!([
        {"name": "shots", "path": dir, "base": "main", "proving": "proving"},
    ]);
    let path = format!("{}:/usr/bin:/bin", tracker(&scratch, &checkouts).display());
    let mut serve = binary(&scratch, &["serve", "--port", "0"]);
    serve.env_remove(SERVER).env("PATH", &path);
    let served = Served::spawn(serve).expect("it serves");
    let on_server = |args: &[&str]| {
        let args = [args, &["--server", &served.url]].concat();
        let (answer, code) = run(binary(&scratch, &args));
        assert_eq!(code, 0, "{args:?}: {answer}");
        answer
    };
    let shots = dir.join("shots");
    let land = || {
        let proving = ["update-ref", "refs/remotes/origin/proving", "HEAD"];
        git(&scratch, &dir, &proving);
    };
    // Version `seq`, rendered at a commit of its own.
    let draw = |seq: i64| {
        write(&dir, "shots/a.png", &png(4, 3, &format!("{name}{seq}")));
        commit(&scratch, &dir, &format!("v{seq}"));
        on_server(&["add", shots.to_str().unwrap()])
    };
    let project = || inboxed(&on_server(&["inbox"]), &origin)[0].clone();
    let picture = || {
        let desk = served.json("/")["open"].clone();
        desk["cards"][0]["steps"][0]["states"][0]["pictures"][0].clone()
    };
    let stands = || {
        let picture = picture();
        let alignment = &picture["alignment"];
        let seq = |of: &str| picture[of]["seq"].as_i64();
        let word = |of: &str| alignment[of].as_str().unwrap_or("").to_owned();
        (
            word("level"),
            word("mark"),
            seq("version").unwrap(),
            seq("baseline"),
        )
    };
    let is = |level: &str, mark: &str, seq: i64, baseline: Option<i64>| {
        (level.to_owned(), mark.to_owned(), seq, baseline)
    };
    let counts = |acted: u32, changed: u32, never: u32| serde_json::json!({"acted": acted, "changed": changed, "never": never});

    let first = draw(1);
    land();
    assert_eq!(stands(), is("never", "", 1, None));
    assert_eq!(project()["alignment"], counts(0, 0, 1));
    let image = picture()["image"].to_string();
    let look = |seq: i64, at: &str| {
        on_server(&["look", &image, "--version", &seq.to_string(), "--at", at]);
    };
    look(1, "1000000");
    assert_eq!(stands(), is("looked", "", 1, None));
    look(1, "1010000");
    look(1, "1020000");
    assert_eq!(stands(), is("aligned", "", 1, None));

    // A version not landed changes nothing; landed, it is compared with the
    // one last looked at, which is not the one before it. Until one lands,
    // each add that changes the picture names it.
    let named = serde_json::json!(["shots/a.png"]);
    assert_eq!(draw(2)["aligned"], named);
    assert_eq!(draw(3)["aligned"], named, "aligned at what landed");
    assert_eq!(stands(), is("aligned", "", 1, None));
    land();
    assert_eq!(stands(), is("looked", "changed", 3, Some(1)));
    assert_eq!(project()["alignment"], counts(0, 1, 0));
    let news = served.json("/")["projects"][0]["news"].clone();
    assert_eq!((&news["changed"], &news["acted"]), (&1.into(), &0.into()));
    assert_eq!(picture()["looked"]["level"], "aligned", "once looked at");
    look(3, "1020600");
    assert_eq!(stands(), is("aligned", "", 3, Some(2)));

    // Commented on; done at a version that has not landed, it is still.
    let id: i64 = image.parse().unwrap();
    let judge = |seq: i64, comments: serde_json::Value| {
        let body = serde_json::json!({"command": "submit", "review": {
            "batch": first["batch"], "summary": "",
            "images": [{"image": id, "version": seq, "verdict": "needs_change", "comments": comments}],
        }});
        let (status, _, answer) = served.call("POST", "/api/submit", &body.to_string());
        let answer: serde_json::Value = serde_json::from_slice(&answer).unwrap();
        assert_eq!(status, 200, "{answer}");
        answer
    };
    let point = serde_json::json!({"shape": "point", "x": 1, "y": 2});
    let said = judge(
        3,
        serde_json::json!([{"geometry": point, "text": "Larger"}]),
    );
    assert_eq!(stands(), is("commented", "", 3, Some(2)));
    draw(4);
    let comment = said["comments"][0].to_string();
    on_server(&["done", &comment, "--note", "Made it larger"]);
    assert_eq!(stands(), is("commented", "", 3, Some(2)));
    land();
    assert_eq!(stands(), is("never", "acted", 4, Some(3)));
    assert_eq!(project()["alignment"], counts(1, 0, 0));
    // Its note replaced, it was done when it was done.
    on_server(&["look", &image, "--version", "4"]);
    on_server(&["done", &comment, "--note", "Made it larger, twice"]);
    assert_eq!(stands(), is("looked", "", 4, Some(3)));
    let alignment = picture()["alignment"].clone();
    assert_eq!(
        (&alignment["looks"], &alignment["comments"]),
        (&4.into(), &1.into()),
        "{alignment}"
    );

    // A needs change alone is done with its review's summary, its change one
    // of the store; until a fix lands it stays commented, not acted on v4.
    let review = judge(4, serde_json::json!([]))["review"].to_string();
    assert_eq!(stands(), is("commented", "", 4, Some(3)));
    let cursor = on_server(&["db", "export"])["cursor"].clone();
    on_server(&["done", "--summary", &review, "--note", "Redrawn"]);
    assert_eq!(stands(), is("commented", "", 4, Some(3)));
    let changes = on_server(&["changes", "--since", cursor.as_str().unwrap()]);
    let changes = changes["changes"].as_array().unwrap();
    let verdict = changes.iter().find(|one| one["kind"] == "verdict").unwrap();
    assert_eq!(
        (&verdict["from"]["done_looks"], &verdict["to"]["done_looks"]),
        (&serde_json::Value::Null, &4.into()),
        "{changes:?}"
    );
    draw(5);
    assert_eq!(stands(), is("commented", "", 4, Some(3)));
    land();
    assert_eq!(stands(), is("never", "acted", 5, Some(4)));
}

#[cfg(feature = "serve")]
#[test]
fn the_desk_reads_a_picture_s_past_once_opened_and_lists_the_reviews_not_delivered() {
    let scratch = Scratch::new("past");
    let name = unique("past");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let bin = tracker(&scratch, &serde_json::json!([]));
    let mut serve = binary(&scratch, &["serve", "--port", "0"]);
    let path = format!("{}:/usr/bin:/bin", bin.display());
    serve.env_remove(SERVER).env("PATH", &path);
    let served = Served::spawn(serve).expect("it serves");
    let on_server = |args: &[&str]| {
        let args = [args, &["--server", &served.url]].concat();
        let (answer, code) = run(binary(&scratch, &args));
        assert_eq!(code, 0, "{args:?}: {answer}");
        answer
    };
    let mut batch = serde_json::Value::Null;
    for round in 1..=3 {
        let file = write(&dir, "a.png", &png(4, 3, &format!("{name}{round}")));
        commit(
            &scratch,
            &dir,
            &format!("Round\n\nScreen-Change: a.png: Round {round}"),
        );
        batch = on_server(&["add", file.to_str().unwrap()])["batch"].clone();
    }
    let open = || served.json("/")["open"].clone();
    let shown = open()["cards"][0]["steps"][0]["states"][0]["pictures"][0].clone();
    let image = shown["image"].as_i64().unwrap();
    let past = |seq: i64| served.json(&format!("/images/{image}/versions/{seq}/past"));
    let seqs = |past: &serde_json::Value| -> Vec<i64> {
        let versions = past["versions"].as_array().unwrap().iter();
        versions.map(|one| one["seq"].as_i64().unwrap()).collect()
    };
    assert_eq!(seqs(&past(3)), [3, 2, 1]);
    assert_eq!(past(3)["said"], serde_json::json!([]));
    assert_eq!(
        past(3)["changes"],
        serde_json::json!({"2": ["Round 3"], "1": ["Round 3", "Round 2"]})
    );
    let changes = &open()["changes"];
    assert_eq!(changes[image.to_string()], serde_json::json!(["Round 3"]));
    // None newer than the one shown.
    assert_eq!(seqs(&past(2)), [2, 1]);
    for nothing in ["versions/9/past", "versions/x/past"] {
        let path = format!("/api/images/{image}/{nothing}");
        assert_eq!(served.call("GET", &path, "").0, 404, "{path}");
    }

    let submit = |batch: &serde_json::Value, summary: &str, images: serde_json::Value| {
        let review = serde_json::json!({"batch": batch, "summary": summary, "images": images});
        let request = serde_json::json!({"command": "submit", "review": review});
        let (status, _, answer) = served.call("POST", "/api/submit", &request.to_string());
        let answer: serde_json::Value = serde_json::from_slice(&answer).unwrap();
        assert_eq!(status, 200, "{answer}");
        answer
    };
    let point = serde_json::json!({"shape": "point", "x": 1, "y": 2});
    let none = serde_json::Value::Null;
    let first = submit(
        &none,
        "",
        serde_json::json!([{"image": image, "version": 1, "verdict": null,
            "comments": [{"geometry": point, "text": "Larger"}]}]),
    );
    let second = submit(
        &none,
        "Redraw it",
        serde_json::json!([{"image": image, "version": 2, "verdict": "needs_change", "comments": []}]),
    );
    // A summary alone, of the batch; nothing of it is said of the picture.
    let third = submit(&batch, "Where is the rest?", serde_json::json!([]));
    on_server(&[
        "done",
        &first["comments"][0].to_string(),
        "--note",
        "Done so",
    ]);
    let said = |past: serde_json::Value| -> Vec<serde_json::Value> {
        let said = past["said"].as_array().unwrap().iter();
        said.map(|one| {
            serde_json::json!([
                one["version"],
                one["geometry"],
                one["text"],
                one["state"],
                one["note"],
                one["fresh"]
            ])
        })
        .collect()
    };
    assert_eq!(
        said(past(3)),
        [
            serde_json::json!([2, null, "Redraw it", "unread", null, false]),
            serde_json::json!([1, point, "Larger", "done", "Done so", true]),
        ]
    );
    // Looked at since, its note is no news.
    on_server(&["look", &image.to_string(), "--version", "3"]);
    assert_eq!(said(past(3))[1][5], false);

    // No checkout takes them: each is told, with why.
    let undelivered = open()["undelivered"].as_array().unwrap().clone();
    let ids: Vec<&serde_json::Value> = undelivered.iter().map(|one| &one["id"]).collect();
    assert_eq!(ids, [&first["review"], &second["review"], &third["review"]]);
    let html = served.page("/?project=1");
    assert_eq!(html.matches("class=deliver ").count(), 3, "{html}");
    assert!(html.contains("has the origin"), "{html}");
}

/// A PNG 4 by 3, every pixel of the grey `shade`.
fn grey(shade: u8) -> Vec<u8> {
    let picture = image::RgbImage::from_pixel(4, 3, image::Rgb([shade; 3]));
    let mut bytes = std::io::Cursor::new(Vec::new());
    let written = picture.write_to(&mut bytes, image::ImageFormat::Png);
    written.expect("the picture");
    bytes.into_inner()
}

/// The id of the image at `path` of the project `origin` names, in `export`.
fn image_id(export: &serde_json::Value, origin: &str, path: &str) -> i64 {
    let project = origin.trim_start_matches("https://");
    let mut projects = rows(export, "projects").iter();
    let project = &projects.find(|row| row["origin"] == project).unwrap()["id"];
    let mut images = rows(export, "images").iter();
    let image = images.find(|row| row["project"] == *project && row["path"] == path);
    image.unwrap()["id"].as_i64().unwrap()
}

/// `count` looks at version 1 of `image`, each counted.
fn look(scratch: &Scratch, image: i64, count: i64) {
    for at in 1..=count {
        let (image, at) = (image.to_string(), (at * 10_000).to_string());
        let args = ["look", &image, "--version", "1", "--at", &at];
        let (answer, code) = run(binary(scratch, &args));
        assert_eq!(code, 0, "{answer}");
    }
}

#[test]
fn alignment_answers_each_picture_s_level_and_what_was_said_and_marks_nothing_read() {
    let scratch = Scratch::new("alignment");
    let origin = format!(
        "https://example.test/lightbox-tests/{}",
        unique("alignment")
    );
    let dir = repo(&scratch, "repo", Some(&origin));
    let shots = dir.join("shots");
    let states = ["agreed", "moved", "never", "said", "seen"];
    let named = |state: &&'static str| (format!("{state}.png"), "people", *state, "en");
    manifest(&shots, &states.iter().map(named).collect::<Vec<_>>());
    for state in states {
        write(&shots, &format!("{state}.png"), &grey(100));
    }
    write(&dir, "loose/icon.png", &grey(100));
    let (added, code) = add(&scratch, &[&dir], &[]);
    assert_eq!(code, 0, "{added}");
    let exported = export(&scratch);
    let image = |state: &str| image_id(&exported, &origin, &format!("shots/{state}.png"));
    for (state, looks) in [("agreed", 3), ("moved", 3), ("seen", 2), ("said", 3)] {
        look(&scratch, image(state), looks);
    }
    write(&shots, "moved.png", &grey(200));
    add(&scratch, &[&dir], &[]);
    let point = serde_json::json!({"shape": "point", "x": 1, "y": 2});
    let review = serde_json::json!({
        "kind": "lightbox.review", "version": 1, "batch": null, "summary": "",
        "images": [{"image": image("said"), "version": 1, "verdict": null,
                    "comments": [{"geometry": point, "text": "Larger"}]}],
    });
    let (submitted, code) = submit(binary(&scratch, &["submit", "-"]), &review);
    assert_eq!(code, 0, "{submitted}");

    // Run below the worktree's root, as anywhere in it.
    let alignment = |args: &[&str]| {
        let mut command = binary(&scratch, &[&["alignment"], args].concat());
        let (answer, code) = run({
            command.current_dir(&shots);
            command
        });
        assert_eq!(code, 0, "{args:?}: {answer}");
        answer
    };
    let whole = alignment(&[]);
    assert_eq!(whole["project"], origin.trim_start_matches("https://"));
    let stands = |answer: &serde_json::Value| -> Vec<serde_json::Value> {
        let pictures = answer["pictures"].as_array().unwrap().iter();
        pictures
            .map(|one| {
                serde_json::json!([
                    one["path"],
                    one["state"],
                    one["alignment"],
                    one["looks"],
                    one["changed"]
                ])
            })
            .collect()
    };
    assert_eq!(
        stands(&whole),
        [
            serde_json::json!(["loose/icon.png", null, "never", 0, false]),
            serde_json::json!(["shots/agreed.png", "agreed", "aligned", 3, false]),
            serde_json::json!(["shots/moved.png", "moved", "looked", 3, true]),
            serde_json::json!(["shots/never.png", "never", "never", 0, false]),
            serde_json::json!(["shots/said.png", "said", "commented", 3, false]),
            serde_json::json!(["shots/seen.png", "seen", "looked", 2, false]),
        ]
    );
    let variant = serde_json::json!({"language": "en", "appearance": "light"});
    assert_eq!(whole["pictures"][1]["screen"], "people");
    assert_eq!(whole["pictures"][1]["variant"], variant);
    assert_eq!(whole["pictures"][1]["comments"], serde_json::json!([]));

    // Narrowed, by each and by all.
    let paths = |args: &[&str]| -> Vec<String> {
        let answer = alignment(args);
        let pictures = answer["pictures"].as_array().unwrap().iter();
        pictures
            .map(|one| one["path"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(paths(&["--screen", "people"]).len(), 5);
    assert_eq!(paths(&["--state", "seen"]), ["shots/seen.png"]);
    assert_eq!(
        paths(&["loose/", "shots/seen.png"]),
        ["loose/icon.png", "shots/seen.png"]
    );
    assert!(paths(&["--screen", "people", "loose"]).is_empty());

    // What was said is unread still, until `feedback` prints it; then its
    // state and note are answered.
    let said = || alignment(&["--state", "said"])["pictures"][0].clone();
    let comment = |one: serde_json::Value| {
        let one = &one["comments"][0];
        ["id", "version", "geometry", "text", "state", "note"].map(|field| one[field].clone())
    };
    let id = submitted["comments"][0].clone();
    let is = |state: &str, note: Option<&str>| {
        let (state, note) = (state.into(), note.into());
        [
            id.clone(),
            1.into(),
            point.clone(),
            "Larger".into(),
            state,
            note,
        ]
    };
    assert_eq!(comment(said()), is("unread", None));
    let (feedback, _) = run(binary(
        &scratch,
        &["feedback", &submitted["review"].to_string()],
    ));
    assert_eq!(feedback["feedback"][0]["id"], id, "{feedback}");
    assert_eq!(comment(said()), is("read", None));
    run(binary(
        &scratch,
        &["done", &id.to_string(), "--note", "Made it larger"],
    ));
    assert_eq!(comment(said()), is("done", Some("Made it larger")));
    assert_eq!(said()["alignment"], "commented", "not redrawn yet");
    write(&shots, "said.png", &grey(150));
    add(&scratch, &[&dir], &[]);
    assert_eq!(said()["alignment"], "never", "not looked at since");

    // In no repo, refused as `add` is.
    let mut outside = binary(&scratch, &["alignment"]);
    outside.current_dir(&scratch.0);
    let (refused, code) = run(outside);
    assert_eq!(
        (&refused["faults"][0]["code"], code),
        (&"not_in_repo".into(), 1)
    );
}

#[test]
fn add_names_an_aligned_picture_it_changed_visibly_and_no_other() {
    let scratch = Scratch::new("add-aligned");
    let origin = format!(
        "https://example.test/lightbox-tests/{}",
        unique("add-aligned")
    );
    let dir = repo(&scratch, "repo", Some(&origin));
    let files = [
        "agreed.png",
        "faint.png",
        "kept.png",
        "never.png",
        "seen.png",
    ];
    let draw = |shades: [u8; 5]| {
        for (file, shade) in files.iter().zip(shades) {
            write(&dir, file, &grey(shade));
        }
    };
    let added = |flags: &[&str]| {
        let (answer, code) = add(&scratch, &[&dir], flags);
        assert_eq!(code, 0, "{answer}");
        answer
    };
    draw([100; 5]);
    assert_eq!(added(&[]).get("aligned"), None);
    let exported = export(&scratch);
    for (file, looks) in files.iter().zip([3, 3, 3, 0, 2]) {
        look(&scratch, image_id(&exported, &origin, file), looks);
    }
    // 24 of 255 off is what no eye finds.
    draw([200, 124, 100, 200, 200]);
    let named = serde_json::json!(["agreed.png"]);
    let dry = added(&["--dry-run"]);
    assert_eq!(dry["aligned"], named, "{dry}");
    let wrote = added(&[]);
    assert_eq!(wrote["aligned"], named, "{wrote}");
    assert_eq!(wrote["images"], dry["images"]);
    // Changed already, it is aligned no more; and back as the person last
    // saw it, nothing they agreed with is changed.
    draw([50, 124, 100, 200, 200]);
    assert_eq!(added(&[]).get("aligned"), None);
    draw([100, 124, 100, 200, 200]);
    assert_eq!(added(&[]).get("aligned"), None);
}

#[test]
fn add_names_each_screen_state_changed_visibly_until_a_commit_says_what_changed() {
    let scratch = Scratch::new("described");
    let name = unique("described");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let shots = ["en", "de"].map(|one| (format!("{one}.png"), "people", "list", one));
    manifest(&dir, &shots);
    // Two variants of one state, one picture no eye finds changed, and one no
    // manifest names.
    let draw = |shades: [u8; 4]| {
        for (file, shade) in ["en.png", "de.png", "faint.png", "loose.png"]
            .iter()
            .zip(shades)
        {
            write(&dir, file, &grey(shade));
        }
    };
    let undescribed = |flags: &[&str]| {
        let (answer, code) = add(&scratch, &[&dir], flags);
        assert_eq!(code, 0, "{answer}");
        answer.get("undescribed").cloned().unwrap_or_default()
    };
    let none = serde_json::Value::Null;
    let texts = |path: &str| -> Vec<Vec<String>> {
        let exported = export(&scratch);
        let image = image_id(&exported, &origin, path);
        let versions = rows(&exported, "versions").iter();
        let read = |row: &serde_json::Value| -> Vec<String> {
            let texts = row["texts"].as_str().unwrap_or("[]");
            let texts: Vec<serde_json::Value> = serde_json::from_str(texts).unwrap();
            let texts = texts.iter().map(|one| one["text"].as_str().unwrap());
            texts.map(str::to_owned).collect()
        };
        versions
            .filter(|row| row["image"] == image)
            .map(read)
            .collect()
    };
    commit(
        &scratch,
        &dir,
        "Faint\n\nScreen-Change: faint.png: Drawn first",
    );
    draw([100; 4]);
    assert_eq!(undescribed(&[]), none, "new pictures need no text");
    // One a commit does say something of keeps it.
    assert_eq!(texts("faint.png"), [["Drawn first"]]);
    assert_eq!(texts("loose.png"), [[""; 0]]);
    draw([200, 200, 124, 200]);
    let both = serde_json::json!(["loose.png", "people/list"]);
    assert_eq!(undescribed(&["--dry-run"]), both);
    assert_eq!(undescribed(&[]), both);
    // Drawn again as it is, it is still asked for, until a commit says it.
    assert_eq!(undescribed(&[]), both);
    commit(
        &scratch,
        &dir,
        "Rows\n\nScreen-Change: people/list: 每行更亮:\n  一眼能读\nScreen-Change: people/other: Not this\nCo-Authored-By: a <a@example.test>",
    );
    assert_eq!(
        undescribed(&["--dry-run"]),
        serde_json::json!(["loose.png"])
    );
    assert_eq!(undescribed(&[]), serde_json::json!(["loose.png"]));
    commit(
        &scratch,
        &dir,
        "Loose\n\nScreen-Change: loose.png: Brighter",
    );
    assert_eq!(undescribed(&[]), none);
    let said = vec!["每行更亮: 一眼能读".to_owned()];
    assert_eq!(texts("de.png"), [vec![], said.clone()]);
    // What was said of one change says nothing of the next.
    draw([50, 200, 124, 200]);
    assert_eq!(undescribed(&[]), serde_json::json!(["people/list"]));
    commit(&scratch, &dir, "Dark\n\nScreen-Change: people: Darker");
    assert_eq!(undescribed(&[]), none);
    assert_eq!(
        texts("en.png"),
        [vec![], said.clone(), vec!["Darker".to_owned()]]
    );
    assert_eq!(
        texts("de.png"),
        [vec![], said],
        "its picture did not change"
    );
}

#[test]
fn add_names_the_screen_change_lines_a_commit_holds_outside_its_trailers() {
    let scratch = Scratch::new("misplaced");
    let name = unique("misplaced");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let shots = [("en.png".to_owned(), "people", "list", "en")];
    manifest(&dir, &shots);
    let added = |flags: &[&str]| {
        let (answer, code) = add(&scratch, &[&dir], flags);
        assert_eq!(code, 0, "{answer}");
        answer
    };
    write(&dir, "en.png", &grey(100));
    write(&dir, "loose.png", &grey(100));
    commit(&scratch, &dir, "First");
    assert_eq!(added(&[]).get("misplaced"), None);
    // A blank line before `Co-Authored-By` leaves the lines out of the
    // trailers git reads.
    write(&dir, "en.png", &grey(200));
    write(&dir, "loose.png", &grey(200));
    commit(
        &scratch,
        &dir,
        "Rows\n\nScreen-Change: people/list: Brighter\nScreen-Change: loose.png: Brighter too\n\nCo-Authored-By: a <a@example.test>",
    );
    let sha = git(&scratch, &dir, &["rev-parse", "HEAD"]);
    let misplaced = serde_json::json!([
        {"commit": sha, "of": "loose.png", "text": "Brighter too"},
        {"commit": sha, "of": "people/list", "text": "Brighter"},
    ]);
    for flags in [&["--dry-run"][..], &[]] {
        let answer = added(flags);
        assert_eq!(answer["misplaced"], misplaced, "{answer}");
        // Still not read: the gate that fails on it stays red.
        assert_eq!(
            answer["undescribed"],
            serde_json::json!(["loose.png", "people/list"])
        );
    }
    // In the last paragraph, they are read, and nothing is misplaced.
    write(&dir, "en.png", &grey(50));
    write(&dir, "loose.png", &grey(50));
    commit(
        &scratch,
        &dir,
        "Rows again\n\nScreen-Change: people/list: Darker\nScreen-Change: loose.png: Darker too\nCo-Authored-By: a <a@example.test>",
    );
    let answer = added(&[]);
    assert_eq!(answer.get("misplaced"), None, "{answer}");
    assert_eq!(answer.get("undescribed"), None, "{answer}");
}

#[cfg(feature = "serve")]
#[test]
fn serve_rejects_non_loopback_host_cross_site_wrong_content_type_and_oversized_posts() {
    use std::io::{Read, Write};
    use std::time::{Duration, Instant};

    let scratch = Scratch::new("http-security");
    let served = Served::start(&scratch, &["--port", "0"]).expect("it serves");
    let address = served.url.trim_start_matches("http://");

    let send = |request: &str| -> (u16, String, Vec<u8>) {
        let mut stream = std::net::TcpStream::connect(address).expect("it answers");
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        let end = answer
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .unwrap_or_else(|| panic!("no head in {:?}", String::from_utf8_lossy(&answer)));
        let head = String::from_utf8_lossy(&answer[..end]).into_owned();
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        (status, head, answer[end + 4..].to_vec())
    };

    let doctor = r#"{"command":"doctor"}"#;
    let submit = r#"{"command":"submit","review":{"summary":"x","images":[]}}"#;

    // Non-loopback or missing Host is rejected on both pages and commands.
    for req in [
        "GET /api/version HTTP/1.1\r\nHost: evil.example\r\nConnection: close\r\n\r\n".to_owned(),
        "GET /api/version HTTP/1.1\r\nConnection: close\r\n\r\n".to_owned(),
        format!(
            "POST /doctor HTTP/1.1\r\nHost: evil.example\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{doctor}",
            doctor.len()
        ),
        format!(
            "POST /doctor HTTP/1.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{doctor}",
            doctor.len()
        ),
    ] {
        let (status, _, body) = send(&req);
        assert_eq!(status, 403, "{req}: {}", String::from_utf8_lossy(&body));
    }

    // Sec-Fetch-Site: cross-site and non-loopback Origin are rejected on both pages and commands.
    for extra in [
        "Sec-Fetch-Site: cross-site\r\n",
        "Origin: https://evil.example\r\n",
        "Origin: null\r\n",
    ] {
        let page_get = format!(
            "GET /api/version HTTP/1.1\r\nHost: {address}\r\n{extra}Connection: close\r\n\r\n"
        );
        let page_post = format!(
            "POST /api/submit HTTP/1.1\r\nHost: {address}\r\n{extra}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{submit}",
            submit.len()
        );
        let cmd_post = format!(
            "POST /doctor HTTP/1.1\r\nHost: {address}\r\n{extra}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{doctor}",
            doctor.len()
        );
        for req in [page_get, page_post, cmd_post] {
            let (status, _, body) = send(&req);
            assert_eq!(status, 403, "{req}: {}", String::from_utf8_lossy(&body));
        }
    }

    // Loopback Origin and same-origin Sec-Fetch-Site are accepted.
    let ok = "GET /api/version HTTP/1.1\r\nHost: localhost:7878\r\nOrigin: http://localhost:7878\r\nSec-Fetch-Site: same-origin\r\nConnection: close\r\n\r\n";
    assert_eq!(send(ok).0, 200);

    // POST /api/* with Content-Type: text/plain is rejected with a JSON error.
    let plain_page = format!(
        "POST /api/submit HTTP/1.1\r\nHost: {address}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{submit}",
        submit.len()
    );
    let (status, head, body) = send(&plain_page);
    assert_eq!(status, 415, "{}", String::from_utf8_lossy(&body));
    assert_eq!(header(&head, "content-type"), "application/json");
    let parsed: serde_json::Value = serde_json::from_slice(&body).expect("JSON error");
    assert!(parsed["error"].is_string(), "{parsed}");

    // Command POSTs reject text/plain and multipart on JSON-only endpoints.
    let plain_cmd = format!(
        "POST /doctor HTTP/1.1\r\nHost: {address}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{doctor}",
        doctor.len()
    );
    assert_eq!(send(&plain_cmd).0, 400);
    let multipart_body = "--b\r\nContent-Disposition: form-data; name=\"request\"\r\n\r\n{\"command\":\"feedback\"}\r\n--b--\r\n";
    let multipart_cmd = format!(
        "POST /feedback HTTP/1.1\r\nHost: {address}\r\nContent-Type: multipart/form-data; boundary=b\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{multipart_body}",
        multipart_body.len()
    );
    assert_eq!(send(&multipart_cmd).0, 400);

    // POST /api/submit exceeding REVIEW_LIMIT receives 413 JSON promptly
    // without waiting to drain an advertised 100 MiB unread body.
    let oversized = format!(
        "POST /api/submit HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: 104857600\r\n\r\n"
    );
    let started = Instant::now();
    let (status, head, body) = send(&oversized);
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "413 took {:?}",
        started.elapsed()
    );
    assert_eq!(status, 413, "{}", String::from_utf8_lossy(&body));
    assert_eq!(header(&head, "content-type"), "application/json");
    assert!(head.contains("Connection: close"), "{head}");
    let parsed: serde_json::Value = serde_json::from_slice(&body).expect("JSON 413 error");
    assert!(parsed["error"].is_string(), "{parsed}");
}

#[cfg(all(feature = "serve", unix))]
#[test]
fn serve_drains_an_in_flight_page_submit_on_sigterm() {
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};

    let scratch = Scratch::new("drain-page");
    let name = unique("drain-page");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    write(&dir, "shots/a.png", &png(40, 30, &name));
    let mut add = binary(&scratch, &["add"]);
    add.env_remove(SERVER).arg(&dir);
    let (added, code) = run(add);
    assert_eq!(code, 0, "{added}");

    // Stand-in factorium that signals when delivery starts, sleeps briefly
    // so SIGTERM arrives mid-request, then completes delivery.
    let bin = scratch.0.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let checkouts = serde_json::json!([{"name": "shots", "path": dir, "base": "main"}]);
    std::fs::write(scratch.0.join("checkouts.json"), checkouts.to_string()).unwrap();
    let marker = scratch.0.join("in-flight");
    let script = format!(
        r#"#!/bin/sh
case "$1 $2" in
    "checkout list") cat "{dir}/checkouts.json" ;;
    "issue list") echo "[]" ;;
    "issue add")
        cat >/dev/null
        touch "{marker}"
        sleep 0.3
        echo '{{"number": 99}}' ;;
esac
"#,
        dir = scratch.0.display(),
        marker = marker.display(),
    );
    let factorium = bin.join("factorium");
    std::fs::write(&factorium, script).unwrap();
    std::fs::set_permissions(&factorium, std::fs::Permissions::from_mode(0o755)).unwrap();

    let mut serve_cmd = binary(&scratch, &["serve", "--port", "0"]);
    serve_cmd.env("PATH", format!("{}:/usr/bin:/bin", bin.display()));
    let mut served = Served::spawn(serve_cmd).expect("it serves");
    let image = pictures(&batch_on(&served, &added["batch"]))[0]["image"].clone();
    let body = serde_json::json!({
        "command": "submit",
        "review": {
            "batch": added["batch"],
            "summary": "fix during drain",
            "images": [{"image": image, "version": 1, "verdict": "needs_change", "comments": []}],
        }
    })
    .to_string();

    let url = served.url.clone();
    let submitting = std::thread::spawn(move || {
        use std::io::{Read, Write};
        let address = url.trim_start_matches("http://");
        let mut stream = std::net::TcpStream::connect(address).expect("it answers");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let req = format!(
            "POST /api/submit HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(req.as_bytes()).unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        let end = answer
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("a head");
        let head = String::from_utf8_lossy(&answer[..end]).into_owned();
        let status: u16 = head.split(' ').nth(1).unwrap().parse().unwrap();
        let json: serde_json::Value = serde_json::from_slice(&answer[end + 4..]).expect("JSON");
        (status, json)
    });

    // Wait until `POST /api/submit` is mid-flight inside `factorium issue add`.
    let started = Instant::now();
    while !marker.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "never entered factorium"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    // A connection that has sent nothing is let go at once, not waited on
    // for the 10 s its first line may take.
    let address = served.url.trim_start_matches("http://");
    let _silent = std::net::TcpStream::connect(address).expect("it answers");
    let connected = Instant::now();
    let pid = served.child.id().to_string();
    assert!(
        Command::new("kill")
            .args(["-TERM", &pid])
            .status()
            .unwrap()
            .success()
    );

    let (status, answer) = submitting.join().expect("submit finished");
    assert_eq!(status, 200, "{answer}");
    assert_eq!(
        answer["delivery"],
        serde_json::json!({"state": "delivered", "joined": false, "issue": "shots#99"}),
        "{answer}"
    );
    let exit = served.child.wait().unwrap();
    assert!(exit.success(), "serve drained and exited 0: {exit:?}");
    let waited = connected.elapsed();
    assert!(waited < Duration::from_secs(10), "{waited:?}");
}

#[cfg(all(feature = "serve", feature = "remote"))]
#[test]
fn review_on_server_survives_a_serve_restart_and_returns_feedback() {
    use std::time::Duration;

    let scratch = Scratch::new("review-restart");
    let name = unique("review-restart");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    write(&dir, "shots/a.png", &png(40, 30, &name));

    let port = free_port();
    let port_arg = port.to_string();
    let start = || Served::start(&scratch, &["--port", &port_arg]).expect("it serves");
    let served = start();
    let url = served.url.clone();

    let mut command = binary(&scratch, &["review", "--timeout", "15s", "--server", &url]);
    command.env_remove(SERVER).env("PATH", "/usr/bin:/bin");
    let (mut child, waiting) = reviewing(command, &dir);

    // Stop `serve` and leave the port down long enough for `review` to hit
    // an `unreachable` poll.
    drop(served);
    std::thread::sleep(Duration::from_millis(650));
    assert!(
        matches!(child.try_wait(), Ok(None)),
        "review aborted during transient serve restart"
    );

    // Bring `serve` back on the same port and submit the review.
    let served = start();
    submit_on_page(&served, &waiting["batch"], "survived restart");
    let output = child.wait_with_output().unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&output.stdout).expect("one JSON");
    assert_eq!(output.status.code(), Some(0), "{answer}");
    assert_eq!(
        answer["feedback"][0]["text"], "survived restart",
        "{answer}"
    );
}

/// A repo tracked by a stand-in `factorium` with a proving branch and a
/// server speaking to that tracker.
#[cfg(feature = "serve")]
struct Proving {
    scratch: Scratch,
    name: String,
    origin: String,
    dir: PathBuf,
    served: Served,
}

#[cfg(feature = "serve")]
impl Proving {
    fn start(tag: &str) -> Proving {
        let scratch = Scratch::new(tag);
        let name = unique(tag);
        let origin = format!("https://example.test/lightbox-tests/{name}");
        let dir = repo(&scratch, "repo", Some(&origin));
        let checkouts = serde_json::json!([
            {"name": "shots", "path": dir, "base": "main", "proving": "proving"},
        ]);
        let path = format!("{}:/usr/bin:/bin", tracker(&scratch, &checkouts).display());
        let mut serve = binary(&scratch, &["serve", "--port", "0"]);
        serve.env_remove(SERVER).env("PATH", &path);
        let served = Served::spawn(serve).expect("it serves");
        Proving {
            scratch,
            name,
            origin,
            dir,
            served,
        }
    }

    fn on_server(&self, args: &[&str]) -> serde_json::Value {
        let args = [args, &["--server", &self.served.url]].concat();
        let (answer, code) = run(binary(&self.scratch, &args));
        assert_eq!(code, 0, "{args:?}: {answer}");
        answer
    }

    fn land(&self, rev: &str) {
        git(
            &self.scratch,
            &self.dir,
            &["update-ref", "refs/remotes/origin/proving", rev],
        );
    }
}

#[cfg(feature = "serve")]
#[test]
fn an_unlanded_or_dirty_batch_does_not_alter_landed_metadata_in_inbox_alignment_desk_or_deleted() {
    let env = Proving::start("named-landed");
    let project = env.origin.trim_start_matches("https://");
    let out = env.dir.join("out");
    env.on_server(&["languages", "zh"]);

    // Land two pictures under screen `home`, state `start`, language `zh`.
    write(&out, "a.png", &png(4, 4, &format!("{}-a1", env.name)));
    write(&out, "b.png", &png(4, 4, &format!("{}-b1", env.name)));
    manifest(
        &out,
        &[
            (String::from("a.png"), "home", "start", "zh-Hans"),
            (String::from("b.png"), "home", "start", "zh-Hant"),
        ],
    );
    git(&env.scratch, &env.dir, &["add", "."]);
    commit(&env.scratch, &env.dir, "landed");
    env.land("HEAD");
    env.on_server(&["add", out.to_str().unwrap()]);

    // An unlanded branch renames `a.png`'s screen/state and changes language
    // to `ar`, and changes `b.png` to `ar` in `(home, start)`.
    git(&env.scratch, &env.dir, &["checkout", "-q", "-b", "side"]);
    write(&out, "a.png", &png(4, 4, &format!("{}-a2", env.name)));
    manifest(
        &out,
        &[
            (String::from("a.png"), "wrong", "hijacked", "ar"),
            (String::from("b.png"), "home", "start", "ar"),
        ],
    );
    git(&env.scratch, &env.dir, &["add", "."]);
    commit(&env.scratch, &env.dir, "unlanded");
    env.on_server(&["add", out.to_str().unwrap()]);

    // And a dirty local render changes metadata further.
    write(&env.dir, "dirty.txt", b"uncommitted");
    manifest(
        &out,
        &[
            (String::from("a.png"), "dirty", "broken", "fr"),
            (String::from("b.png"), "home", "start", "fr"),
        ],
    );
    env.on_server(&["add", out.to_str().unwrap()]);
    std::fs::remove_file(env.dir.join("dirty.txt")).unwrap();
    git(&env.scratch, &env.dir, &["checkout", "--", "."]);

    // Inbox, alignment, and desk all still see the landed metadata.
    let inbox = inboxed(&env.on_server(&["inbox"]), &env.origin);
    assert_eq!(inbox.len(), 1, "{inbox:?}");
    assert_eq!(inbox[0]["alignment"]["never"], 2, "{inbox:?}");

    let mut command = binary(&env.scratch, &["alignment", "--server", &env.served.url]);
    command.current_dir(&env.dir);
    let (aligned, code) = run(command);
    assert_eq!(code, 0, "{aligned}");
    let pic = &aligned["pictures"][0];
    assert_eq!(pic["screen"], "home", "{aligned}");
    assert_eq!(pic["state"], "start", "{aligned}");
    assert_eq!(pic["variant"]["language"], "zh-Hans", "{aligned}");

    let desk = desked(&env.served, &inbox[0]["id"]);
    assert_eq!(desk["cards"].as_array().unwrap().len(), 1, "{desk}");
    assert_eq!(desk["cards"][0]["key"], "screen:home", "{desk}");
    assert_eq!(desk["cards"][0]["steps"][0]["name"], "Start", "{desk}");

    // Retire the directory on main and land: `lightbox deleted` must also keep
    // the landed screen/state/language, not the unlanded/dirty ones.
    git(&env.scratch, &env.dir, &["checkout", "-q", "main"]);
    std::fs::remove_dir_all(&out).unwrap();
    git(&env.scratch, &env.dir, &["add", "-A"]);
    commit(&env.scratch, &env.dir, "retire out");
    env.land("HEAD");
    env.on_server(&["add", "--empty", out.to_str().unwrap()]);

    let deleted = env.on_server(&["deleted", project]);
    assert_eq!(deleted["screens"][0]["screen"], "home", "{deleted}");
    assert_eq!(
        deleted["screens"][0]["states"][0]["state"], "start",
        "{deleted}"
    );
    let languages: Vec<&str> = deleted["screens"][0]["states"][0]["pictures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pic| pic["variant"]["language"].as_str().unwrap())
        .collect();
    assert_eq!(languages, ["zh-Hans", "zh-Hant"], "{deleted}");
}

#[cfg(feature = "serve")]
#[test]
fn a_dirty_or_unlanded_sibling_batch_does_not_block_acted_and_done_before_fix_does_not_prematurely_act()
 {
    let env = Proving::start("remarks-landed");
    let shots = env.dir.join("shots");
    let picture = || {
        let desk = env.served.json("/")["open"].clone();
        desk["cards"][0]["steps"][0]["states"][0]["pictures"][0].clone()
    };
    let stands = || {
        let picture = picture();
        let alignment = &picture["alignment"];
        let word = |of: &str| alignment[of].as_str().unwrap_or("").to_owned();
        (
            word("level"),
            word("mark"),
            picture["version"]["seq"].as_i64().unwrap(),
        )
    };
    let is = |level: &str, mark: &str, seq: i64| (level.to_owned(), mark.to_owned(), seq);

    // Land v1 on main.
    write(
        &env.dir,
        "shots/a.png",
        &png(4, 3, &format!("{}-v1", env.name)),
    );
    git(&env.scratch, &env.dir, &["add", "."]);
    commit(&env.scratch, &env.dir, "v1");
    env.land("HEAD");
    let first = env.on_server(&["add", shots.to_str().unwrap()]);
    let image = picture()["image"].as_i64().unwrap();

    let comment_on = |seq: i64, text: &str| -> String {
        let point = serde_json::json!({"shape": "point", "x": 1, "y": 2});
        let body = serde_json::json!({"command": "submit", "review": {
            "batch": first["batch"], "summary": "",
            "images": [{"image": image, "version": seq, "verdict": "needs_change",
                "comments": [{"geometry": point, "text": text}]}],
        }});
        let (status, _, answer) = env.served.call("POST", "/api/submit", &body.to_string());
        let answer: serde_json::Value = serde_json::from_slice(&answer).unwrap();
        assert_eq!(status, 200, "{answer}");
        answer["comments"][0].to_string()
    };

    // Scenario A: marking `done` BEFORE the fix batch is added or lands must
    // NOT prematurely show `acted` on the old version.
    let c1 = comment_on(1, "Fix spacing");
    assert_eq!(stands(), is("commented", "", 1));
    env.on_server(&["done", &c1, "--note", "Will fix"]);
    assert_eq!(
        stands(),
        is("commented", "", 1),
        "done before fix batch must stay commented on v1"
    );

    // Draw fix v2 on branch `fix-a`, still unlanded.
    git(&env.scratch, &env.dir, &["checkout", "-q", "-b", "fix-a"]);
    write(
        &env.dir,
        "shots/a.png",
        &png(4, 3, &format!("{}-v2", env.name)),
    );
    git(&env.scratch, &env.dir, &["add", "."]);
    commit(&env.scratch, &env.dir, "v2 fix");
    env.on_server(&["add", shots.to_str().unwrap()]);
    assert_eq!(stands(), is("commented", "", 1));

    // Land `fix-a`: now v2 transitions to `acted`.
    env.land("fix-a");
    assert_eq!(stands(), is("never", "acted", 2));
    env.on_server(&["look", &image.to_string(), "--version", "2"]);
    assert_eq!(stands(), is("looked", "", 2));

    // Scenario B: a `dirty = 1` batch AND an unlanded sibling branch batch
    // with higher batch IDs before `done` must NOT prevent a landed fix from
    // transitioning to `acted`.
    let c2 = comment_on(2, "Brighter");
    assert_eq!(stands(), is("commented", "", 2));

    // Branch `fix-b` (from `fix-a`) draws v3.
    git(&env.scratch, &env.dir, &["checkout", "-q", "-b", "fix-b"]);
    write(
        &env.dir,
        "shots/a.png",
        &png(4, 3, &format!("{}-v3", env.name)),
    );
    git(&env.scratch, &env.dir, &["add", "."]);
    commit(&env.scratch, &env.dir, "v3 fix");
    env.on_server(&["add", shots.to_str().unwrap()]);

    // A dirty local render draws v4 on top with a higher batch ID.
    write(&env.dir, "dirty.txt", b"dirty");
    write(
        &env.dir,
        "shots/a.png",
        &png(4, 3, &format!("{}-v4-dirty", env.name)),
    );
    env.on_server(&["add", shots.to_str().unwrap()]);
    std::fs::remove_file(env.dir.join("dirty.txt")).unwrap();
    git(&env.scratch, &env.dir, &["checkout", "--", "."]);

    // A clean unlanded sibling branch draws v5 with an even higher batch ID.
    git(
        &env.scratch,
        &env.dir,
        &["checkout", "-q", "-b", "sibling", "fix-a"],
    );
    write(
        &env.dir,
        "shots/a.png",
        &png(4, 3, &format!("{}-v5-sibling", env.name)),
    );
    git(&env.scratch, &env.dir, &["add", "."]);
    commit(&env.scratch, &env.dir, "v5 sibling");
    env.on_server(&["add", shots.to_str().unwrap()]);

    // Mark c2 done after all those batches; still unlanded -> commented.
    env.on_server(&["done", &c2, "--note", "Made brighter"]);
    assert_eq!(stands(), is("commented", "", 2));

    // Land `fix-b` (leaving dirty batch and `sibling` unlanded): must become `acted` on v3.
    env.land("fix-b");
    assert_eq!(stands(), is("never", "acted", 3));
}

#[cfg(feature = "serve")]
#[test]
fn a_failing_tracker_refuses_inbox_and_desk_while_absent_or_empty_has_no_landing_gate() {
    let env = Proving::start("proved-error");
    let shots = env.dir.join("shots");
    write(
        &env.dir,
        "shots/a.png",
        &png(4, 3, &format!("{}-a1", env.name)),
    );
    git(&env.scratch, &env.dir, &["add", "."]);
    commit(&env.scratch, &env.dir, "unlanded");
    env.on_server(&["add", shots.to_str().unwrap()]);

    // 1. Non-zero exit from `factorium checkout list`: inbox and desk refuse
    // instead of exposing unlanded batches.
    let fail = env.scratch.0.join("fail-checkouts");
    std::fs::write(&fail, "").unwrap();
    let (answer, code) = run(binary(
        &env.scratch,
        &["inbox", "--server", &env.served.url],
    ));
    assert_ne!(code, 0, "expected refusal on non-zero tracker: {answer}");
    assert!(answer["error"].is_string(), "{answer}");
    let (status, _, _) = env.served.call("GET", "/?project=1", "");
    assert_eq!(status, 500, "desk HTML should refuse on tracker failure");
    let (status, _, _) = env.served.call("GET", "/api/", "");
    assert_eq!(status, 500, "desk API should refuse on tracker failure");
    std::fs::remove_file(&fail).unwrap();

    // 2. Invalid JSON from `factorium checkout list`: inbox and desk refuse.
    std::fs::write(env.scratch.0.join("checkouts.json"), "not json").unwrap();
    let (answer, code) = run(binary(
        &env.scratch,
        &["inbox", "--server", &env.served.url],
    ));
    assert_ne!(code, 0, "expected refusal on invalid JSON: {answer}");
    assert!(answer["error"].is_string(), "{answer}");
    let (status, _, _) = env.served.call("GET", "/api/", "");
    assert_eq!(status, 500, "desk API should refuse on invalid JSON");

    // 3. Empty `[]` checkout list: no landing gate, unlanded batch counts.
    std::fs::write(env.scratch.0.join("checkouts.json"), "[]").unwrap();
    let answer = env.on_server(&["inbox"]);
    assert_eq!(inboxed(&answer, &env.origin).len(), 1, "{answer}");
    let (status, _, _) = env.served.call("GET", "/api/", "");
    assert_eq!(status, 200);

    // 4. `factorium` absent from PATH: no landing gate, unlanded batch counts.
    let mut serve_no_tracker = binary(&env.scratch, &["serve", "--port", "0"]);
    serve_no_tracker
        .env_remove(SERVER)
        .env("PATH", "/usr/bin:/bin");
    let served_no_tracker = Served::spawn(serve_no_tracker).expect("it serves");
    let (answer, code) = run(binary(
        &env.scratch,
        &["inbox", "--server", &served_no_tracker.url],
    ));
    assert_eq!(code, 0, "{answer}");
    assert_eq!(inboxed(&answer, &env.origin).len(), 1, "{answer}");
    let (status, _, _) = served_no_tracker.call("GET", "/api/", "");
    assert_eq!(status, 200);
}
