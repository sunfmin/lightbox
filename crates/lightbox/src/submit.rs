//! What `lightbox add` submits, read on the machine it runs on, which may
//! not be the server's: the image files under the paths it was given, and
//! from git the worktree they are in, its origin, branch, commit, the
//! commits that commit descends from, and whether it has changes not
//! committed. Only [`git`] runs git.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use agent_cli_runtime::File;
use lightbox_core::deleted::under;
use lightbox_core::{
    About, Answer, Batch, Declared, EXCUSES, ExcuseFile, FLOWS, Fault, FlowFile, IMAGE_LIMIT,
    IMAGE_PART, Image, MANIFEST, Manifest, Shot, Text, is_image,
};

/// What a run of the paths given to `add` drew.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run {
    /// Its whole suite: the batch speaks for each directory given.
    Whole,
    /// Part of its suite: the batch speaks for no directory.
    Partial,
    /// Nothing: the directories given hold no image any more, and the
    /// batch speaks for each of them.
    Empty,
}

/// The batch of the images under `paths`, submitted by `submitter`, which
/// speaks for each directory of them as `run` says; or the refusal naming
/// every path that cannot be in it.
pub fn batch(paths: &[PathBuf], submitter: String, run: Run) -> Result<Batch, Answer> {
    if run == Run::Empty {
        return emptied(paths, submitter);
    }
    let mut faults = Vec::new();
    let mut files = BTreeSet::new();
    for path in paths {
        collect(path, true, &mut files, &mut faults);
    }
    // Each image's worktree, asked of git once per directory.
    let mut roots: BTreeMap<PathBuf, Option<PathBuf>> = BTreeMap::new();
    let mut found: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    for file in &files {
        let dir = file.parent().unwrap_or(Path::new("/")).to_path_buf();
        let root = roots
            .entry(dir.clone())
            .or_insert_with(|| git::root(&dir))
            .clone();
        match root {
            Some(root) => found.entry(root).or_default().push(file.clone()),
            None => faults.push(Fault::not_in_repo(&shown(file))),
        }
    }
    // The origin of the one worktree a batch can be of.
    let mut origin = None;
    for (root, files) in &found {
        origin = git::origin(root);
        if origin.is_none() {
            let faulty = files
                .iter()
                .map(|file| Fault::no_origin(&shown(file), &shown(root)));
            faults.extend(faulty);
        }
    }
    if found.len() > 1 {
        let roots: Vec<String> = found.keys().map(|root| shown(root)).collect();
        faults.push(Fault::many_worktrees(&roots));
    }
    if !faults.is_empty() {
        return Err(Answer::refused(faults));
    }
    let Some((root, files)) = found.into_iter().next() else {
        return Err(Answer::refused(vec![Fault::no_images()]));
    };
    let mut manifests = Manifests::default();
    let mut images = Vec::new();
    for file in files {
        let shot = manifests.shot(&root, &file);
        images.push(Image {
            path: slashed(&root, &file),
            file: read(&file)?,
            shot,
        });
    }
    let declared = declared(&root, &mut manifests.faults);
    if !manifests.faults.is_empty() {
        return Err(Answer::refused(manifests.faults));
    }
    images.sort_by(|a, b| a.path.cmp(&b.path));
    let (mut given, mut directories) = (Vec::new(), BTreeSet::new());
    for path in paths.iter().filter_map(|path| path.canonicalize().ok()) {
        let Some(from_root) = from_root(&root, &path) else {
            continue;
        };
        if path.is_dir() && run == Run::Whole {
            directories.insert(from_root.clone());
        }
        given.push(from_root);
    }
    let directories = directories.into_iter().collect();
    let origin = origin.unwrap_or_default();
    Ok(made(
        &root,
        origin,
        (given, directories),
        submitter,
        images,
        declared,
    ))
}

/// The batch that says each directory of `paths` holds no image any more,
/// submitted by `submitter`; or the refusal naming each path that cannot
/// be in it, a file or a directory that holds an image among them.
fn emptied(paths: &[PathBuf], submitter: String) -> Result<Batch, Answer> {
    let mut faults = Vec::new();
    let mut found: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    for path in paths {
        if path.is_file() {
            return Err(Answer::usage(format!(
                "{} is a file: `--empty` speaks for directories, each with no image",
                shown(path)
            )));
        }
        let mut images = BTreeSet::new();
        if path.is_dir() {
            collect(path, true, &mut images, &mut faults);
        }
        if !images.is_empty() {
            return Err(Answer::usage(format!(
                "{} holds {} images: `--empty` speaks for a directory with none; add it without `--empty`",
                shown(path),
                images.len()
            )));
        }
        let Some((there, whole)) = resolved(path) else {
            faults.push(Fault::missing(&shown(path)));
            continue;
        };
        match git::root(&there) {
            Some(root) => found.entry(root).or_default().push(whole),
            None => faults.push(Fault::not_in_repo(&shown(path))),
        }
    }
    if found.len() > 1 {
        let roots: Vec<String> = found.keys().map(|root| shown(root)).collect();
        faults.push(Fault::many_worktrees(&roots));
    }
    let mut origin = None;
    for (root, given) in &found {
        origin = git::origin(root);
        if origin.is_none() {
            let faulty = given
                .iter()
                .map(|one| Fault::no_origin(&shown(one), &shown(root)));
            faults.extend(faulty);
        }
    }
    if !faults.is_empty() {
        return Err(Answer::refused(faults));
    }
    let (Some((root, given)), Some(origin)) = (found.into_iter().next(), origin) else {
        return Err(Answer::refused(vec![Fault::no_images()]));
    };
    let declared = declared(&root, &mut faults);
    if !faults.is_empty() {
        return Err(Answer::refused(faults));
    }
    let mut directories: Vec<String> = (given.iter())
        .filter_map(|path| from_root(&root, path))
        .collect();
    directories.sort();
    directories.dedup();
    let given = directories.clone();
    Ok(made(
        &root,
        origin,
        (given, directories),
        submitter,
        Vec::new(),
        declared,
    ))
}

/// `path`, whole, from the worktree's `root`, empty for the root: a
/// directory the worktree is in holds all of it. None for a path outside.
fn from_root(root: &Path, path: &Path) -> Option<String> {
    let inside = if root.starts_with(path) { root } else { path };
    inside.starts_with(root).then(|| slashed(root, inside))
}

/// `path`'s nearest directory that is there, and `path` whole from it,
/// whether or not the rest is there; none for one that cannot be made
/// whole.
fn resolved(path: &Path) -> Option<(PathBuf, PathBuf)> {
    let whole = std::path::absolute(path).ok()?;
    let mut rest = Vec::new();
    let mut at = whole.as_path();
    loop {
        if let Ok(there) = at.canonicalize() {
            let whole = rest
                .iter()
                .rev()
                .fold(there.clone(), |path, part| path.join(part));
            return Some((there, whole));
        }
        rest.push(at.file_name()?);
        at = at.parent()?;
    }
}

/// The batch of the worktree at `root`, whose remote is `origin`, of the
/// paths `given` and the `directories` it speaks for, each from the root,
/// submitted by `submitter`: `images`, and what its repo `declared`.
fn made(
    root: &Path,
    origin: String,
    (given, directories): (Vec<String>, Vec<String>),
    submitter: String,
    images: Vec<Image>,
    declared: Declared,
) -> Batch {
    let (ancestors, told, misplaced) = git::ancestors(root);
    Batch {
        worktree: shown(root),
        origin,
        branch: git::branch(root),
        commit: git::commit(root),
        ancestors,
        told,
        misplaced,
        dirty: git::changed(root)
            .iter()
            .any(|path| !given.iter().any(|given| under(path, given))),
        directories,
        submitter,
        images,
        declared,
    }
}

/// A text item (ADR 0013) of the worktree `dir` is in, submitted by
/// `submitter`; or the refusal saying why it has no project.
pub fn text(
    dir: &Path,
    submitter: String,
    (title, body): (String, String),
    image: Option<About>,
) -> Result<Text, Answer> {
    let (root, origin) = repo(dir)?;
    Ok(Text {
        worktree: shown(&root),
        origin,
        branch: git::branch(&root),
        commit: git::commit(&root),
        submitter,
        title,
        body,
        image,
    })
}

/// The project of the worktree `dir` is in, as `add` answers it; or the
/// refusal saying why it has none.
pub fn project(dir: &Path) -> Result<String, Answer> {
    rooted(dir).map(|(_, project)| project)
}

/// The project of the worktree `dir` is in, and what its repo declares there;
/// or the refusal.
pub fn declaring(dir: &Path) -> Result<(String, Declared), Answer> {
    let (root, project) = rooted(dir)?;
    let mut faults = Vec::new();
    let declared = declared(&root, &mut faults);
    match faults.is_empty() {
        true => Ok((project, declared)),
        false => Err(Answer::refused(faults)),
    }
}

/// The root of the worktree `dir` is in, and its project; or the refusal.
fn rooted(dir: &Path) -> Result<(PathBuf, String), Answer> {
    let (root, origin) = repo(dir)?;
    match lightbox_core::project(&origin) {
        Some(project) => Ok((root, project)),
        None => {
            let root = shown(&root);
            Err(Answer::refused(vec![Fault::no_origin(&root, &root)]))
        }
    }
}

/// The root and the origin of the worktree `dir` is in; or the refusal.
fn repo(dir: &Path) -> Result<(PathBuf, String), Answer> {
    let Some(root) = git::root(dir) else {
        return Err(Answer::refused(vec![Fault::not_in_repo(&shown(dir))]));
    };
    let Some(origin) = git::origin(&root) else {
        let fault = Fault::no_origin(&shown(dir), &shown(&root));
        return Err(Answer::refused(vec![fault]));
    };
    Ok((root, origin))
}

/// `file`'s path from `dir`, `/` between its parts.
fn slashed(dir: &Path, file: &Path) -> String {
    let relative = file.strip_prefix(dir).unwrap_or(file);
    let parts = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy());
    parts.collect::<Vec<_>>().join("/")
}

/// The manifests read so far, each directory's once, and what was wrong
/// with them.
#[derive(Default)]
struct Manifests {
    /// Each directory's manifest; none where there is none, or it could
    /// not be read.
    read: BTreeMap<PathBuf, Option<Manifest>>,
    faults: Vec<Fault>,
}

impl Manifests {
    /// What the image `file` of the worktree at `root` shows: as the one
    /// manifest that names it says, in its directory or one above it up
    /// to `root`. One named by two manifests is a fault.
    fn shot(&mut self, root: &Path, file: &Path) -> Option<Shot> {
        let mut found: Vec<(PathBuf, Shot)> = Vec::new();
        for dir in file.ancestors().skip(1) {
            if !dir.starts_with(root) {
                break;
            }
            let named = self
                .manifest(dir)
                .and_then(|manifest| manifest.images.get(&slashed(dir, file)).cloned());
            if let Some(shot) = named {
                found.push((dir.join(MANIFEST), shot));
            }
        }
        if found.len() > 1 {
            let named: Vec<String> = found.iter().map(|(manifest, _)| shown(manifest)).collect();
            let message = format!(
                "{} is named by more than one manifest: {}",
                shown(file),
                named.join(", ")
            );
            self.faults.push(Fault::bad_manifest(message));
        }
        found.pop().map(|(_, shot)| shot)
    }

    /// The manifest in `dir`, read the first time it is asked for.
    fn manifest(&mut self, dir: &Path) -> Option<&Manifest> {
        let faults = &mut self.faults;
        let read = self.read.entry(dir.to_path_buf());
        read.or_insert_with(|| {
            read_as(
                &dir.join(MANIFEST),
                faults,
                Manifest::faults,
                Fault::bad_manifest,
            )
        })
        .as_ref()
    }
}

/// What the repo at `root` declares in its flow file and its excuse file,
/// each none when it is not there; what is wrong with them is a fault.
fn declared(root: &Path, faults: &mut Vec<Fault>) -> Declared {
    let flows = &root.join(FLOWS);
    let flows = read_as(flows, faults, FlowFile::faults, Fault::bad_flows);
    let excuses = &root.join(EXCUSES);
    let excuses = read_as(excuses, faults, ExcuseFile::faults, Fault::bad_excuses);
    let (flows, language) = flows.map(|file| (file.flows, file.language)).unzip();
    Declared {
        flows,
        language: language.flatten(),
        excuses: excuses.map(ExcuseFile::excuses).unwrap_or_default(),
    }
}

/// The JSON file at `file`; none when there is none. One that cannot be read
/// or does not parse is the fault `bad` makes of why, and one that is wrong
/// those `wrong` finds in it.
fn read_as<T: serde::de::DeserializeOwned>(
    file: &Path,
    faults: &mut Vec<Fault>,
    wrong: fn(&T, &str) -> Vec<Fault>,
    bad: fn(String) -> Fault,
) -> Option<T> {
    let bytes = match std::fs::read(file) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        bytes => bytes.map_err(|error| error.to_string()),
    };
    let read =
        bytes.and_then(|bytes| serde_json::from_slice(&bytes).map_err(|error| error.to_string()));
    let found = match &read {
        Ok(read) => wrong(read, &shown(file)),
        Err(error) => vec![bad(format!("{}: {error}", shown(file)))],
    };
    let right = found.is_empty();
    faults.extend(found);
    read.ok().filter(|_| right)
}

/// Adds the image files at `path` to `files`, each by its whole path:
/// the file, or every image under the directory but in `.git`. A path
/// that is not there, or a file named that is not an image, is a fault.
fn collect(path: &Path, named: bool, files: &mut BTreeSet<PathBuf>, faults: &mut Vec<Fault>) {
    if path.is_dir() {
        let Ok(entries) = std::fs::read_dir(path) else {
            faults.push(Fault::missing(&shown(path)));
            return;
        };
        for entry in entries.flatten() {
            if entry.file_name() != ".git" {
                collect(&entry.path(), false, files, faults);
            }
        }
        return;
    }
    let name = path.file_name().map(|name| name.to_string_lossy());
    let image = name.is_some_and(|name| is_image(&name));
    match (path.canonicalize(), image) {
        (Ok(file), true) => {
            files.insert(file);
        }
        (Ok(_), false) if named => faults.push(Fault::not_an_image(&shown(path))),
        (Ok(_), false) => {}
        (Err(_), _) => faults.push(Fault::missing(&shown(path))),
    }
}

/// The image file at `file`, refused when it is past the limit or cannot
/// be read.
fn read(file: &Path) -> Result<File, Answer> {
    let shown = shown(file);
    let bad = |error: std::io::Error| {
        Answer::from(agent_cli_runtime::Refusal::BadFile {
            path: shown.clone(),
            message: error.to_string(),
        })
    };
    if std::fs::metadata(file).map_err(bad)?.len() > IMAGE_LIMIT {
        return Err(Answer::from(agent_cli_runtime::Refusal::TooLarge {
            what: format!("the image {shown}"),
            limit: IMAGE_LIMIT,
        }));
    }
    let bytes = std::fs::read(file).map_err(bad)?;
    let name = file
        .file_name()
        .map_or_else(|| shown.clone(), |name| name.to_string_lossy().into_owned());
    Ok(File {
        part: IMAGE_PART.to_owned(),
        content_type: agent_cli_runtime::content_type_of(&name).to_owned(),
        name,
        bytes,
    })
}

/// `path` as a message writes it.
fn shown(path: &Path) -> String {
    path.display().to_string()
}

/// git's command lines, each the answer of one: none when git fails or
/// answers nothing.
mod git {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use lightbox_core::described::{TRAILER, Told, misplaced as misplaced_in};

    /// What `git -C <dir> <args>` printed, as it printed it.
    fn printed(dir: &Path, args: &[&str]) -> Option<String> {
        let output = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .ok()?;
        let printed = String::from_utf8(output.stdout).ok()?;
        output.status.success().then_some(printed)
    }

    /// What `git -C <dir> <args>` printed, trimmed.
    fn git(dir: &Path, args: &[&str]) -> Option<String> {
        let printed = printed(dir, args)?;
        let printed = printed.trim();
        (!printed.is_empty()).then(|| printed.to_owned())
    }

    /// The root of the worktree `dir` is in.
    pub fn root(dir: &Path) -> Option<PathBuf> {
        let root = git(dir, &["rev-parse", "--show-toplevel"])?;
        PathBuf::from(root).canonicalize().ok()
    }

    /// The URL of the remote `origin` of the repo at `root`.
    pub fn origin(root: &Path) -> Option<String> {
        git(root, &["remote", "get-url", "origin"])
    }

    /// The branch checked out at `root`; none when HEAD is detached.
    pub fn branch(root: &Path) -> Option<String> {
        git(root, &["symbolic-ref", "--quiet", "--short", "HEAD"])
    }

    /// The commit HEAD is at in `root`; none before the first.
    pub fn commit(root: &Path) -> Option<String> {
        git(root, &["rev-parse", "--quiet", "--verify", "HEAD"])
    }

    /// The paths, from `root`, that `git status` says differ from HEAD,
    /// each file not tracked among them, the ignored ones aside; none
    /// when git fails.
    pub fn changed(root: &Path) -> Vec<String> {
        let listed = printed(
            root,
            &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
        );
        let mut paths = Vec::new();
        let mut entries = listed.as_deref().unwrap_or_default().split('\0');
        while let Some(entry) = entries.next() {
            let Some(path) = entry.get(3..).filter(|path| !path.is_empty()) else {
                continue;
            };
            paths.push(path.to_owned());
            // A rename or a copy names the path it was from next.
            if entry.starts_with(['R', 'C']) {
                paths.extend(entries.next().map(str::to_owned));
            }
        }
        paths
    }

    /// The commits HEAD descends from in `root`, its own first, at most
    /// [`lightbox_core::ANCESTORS`], none before the first; what they say
    /// changed in the pictures, their trailers [`TRAILER`], each on one line;
    /// and the lines [`TRAILER`] their messages hold that git does not read
    /// as trailers ([`lightbox_core::described::misplaced`]).
    pub fn ancestors(root: &Path) -> (Vec<String>, Vec<Told>, Vec<Told>) {
        let most = format!("--max-count={}", lightbox_core::ANCESTORS);
        let format = format!(
            "--format=%H%x1d%(trailers:key={TRAILER},valueonly,unfold,separator=%x1f)%x1d%B%x1e"
        );
        let listed = git(root, &["log", &most, &format, "HEAD"]).unwrap_or_default();
        let (mut commits, mut told, mut misplaced) = (Vec::new(), Vec::new(), Vec::new());
        for commit in listed.split_terminator('\x1e') {
            let mut parts = commit.trim_start().splitn(3, '\x1d');
            let sha = parts.next().unwrap_or_default();
            let read: Vec<Told> = parts
                .next()
                .unwrap_or_default()
                .split('\x1f')
                .filter_map(|value| Told::parse(sha, value))
                .collect();
            let message = parts.next().unwrap_or_default();
            misplaced.extend(misplaced_in(sha, message, &read));
            commits.push(sha.to_owned());
            told.extend(read);
        }
        (commits, told, misplaced)
    }
}
