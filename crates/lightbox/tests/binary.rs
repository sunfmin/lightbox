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
    let mut command = Command::new(BINARY);
    command.args(args).env(DB, scratch.db());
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
fn doctor_answers_its_findings_and_the_store_and_exits_0() {
    let (answer, code) = run(binary(&Scratch::new("doctor"), &["doctor"]));
    assert_eq!((&answer["findings"], code), (&serde_json::json!([]), 0));
    let tables = answer["store"]["tables"]
        .as_object()
        .expect("rows per table");
    let mut names: Vec<&str> = tables.keys().map(String::as_str).collect();
    names.sort_unstable();
    let expected = ["batch_images", "batches", "images", "projects", "versions"];
    assert_eq!(names, expected, "{answer}");
    assert!(answer["store"]["blob_bytes"].is_u64(), "{answer}");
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
    let changed = write(&other, "shots/home.png", &png(4, 3, &format!("{name}-2")));
    let (answer, code) = add(&scratch, &[&changed], &[]);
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
fn dry_run_answers_the_write_and_writes_no_row_and_no_blob() {
    let scratch = Scratch::new("dry");
    let name = unique("dry");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let project = format!("example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let bytes = png(2, 2, &name);
    let file = write(&dir, "x.png", &bytes);
    let blobs = scratch.blobs();
    let (dry, code) = add(&scratch, &[&file], &["--dry-run"]);
    assert_eq!(code, 0, "{dry}");
    assert_eq!(outcome(&dry, "x.png"), ("new".to_owned(), 1));
    assert!(history(&export(&scratch), &project, "x.png").is_empty());
    let projects = rows(&export(&scratch), "projects").clone();
    assert!(!projects.iter().any(|row| row["origin"] == project.as_str()));
    assert_eq!(scratch.blobs(), blobs, "a dry run wrote a blob");
    let (written, code) = add(&scratch, &[&file], &[]);
    assert_eq!(code, 0, "{written}");
    assert_eq!(
        written["images"], dry["images"],
        "a dry run answers its write"
    );
    let sha = written["images"][0]["sha256"].as_str().unwrap().to_owned();
    if let Some(blobs) = scratch.blobs() {
        assert_eq!(blobs, std::slice::from_ref(&sha));
        let blob = scratch.0.join("store").join("blobs").join(&sha);
        assert_eq!(std::fs::read(blob).unwrap(), bytes);
    }
    assert_eq!(history(&export(&scratch), &project, "x.png"), [(1, sha)]);
}

#[test]
fn doctor_shows_the_bytes_the_blobs_take() {
    let scratch = Scratch::new("bytes");
    let name = unique("bytes");
    let origin = format!("https://example.test/lightbox-tests/{name}");
    let dir = repo(&scratch, "repo", Some(&origin));
    let bytes = |answer: &serde_json::Value| answer["store"]["blob_bytes"].as_u64().unwrap();
    let before = bytes(&run(binary(&scratch, &["doctor"])).0);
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
}
