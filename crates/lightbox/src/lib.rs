//! The `lightbox` binary: it parses a command into a `Request`, carries it
//! to `handle` (in-process, the feature `local`), and prints its `Answer`
//! with the exit code the answer derives.
//!
//! Its features choose the build: `local`, the default, calls `handle` in
//! this process; `serve` adds `lightbox serve`, which serves that `handle`
//! over HTTP; `remote` carries each command to the server `--server` names.
//! The client build, `--no-default-features --features remote`, has no
//! `handle` and no store.

use std::{
    ffi::OsString,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

use agent_cli_runtime::changes::ChangesCommand;
use agent_cli_runtime::stream;
use agent_help::Help;
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand, error::ErrorKind};

// Apart from the imports above, so its place does not hang on the name.
#[cfg(feature = "remote")]
use lightbox_core::SERVER;
use lightbox_core::display::{Appearance, Width};
use lightbox_core::{Answer, Doable, Refusal, Request, VERSION};
#[cfg(feature = "local")]
use lightbox_service as service;

mod review;
#[cfg(feature = "serve")]
mod serve;
mod submit;
#[cfg(feature = "serve")]
mod web;

#[cfg(not(any(feature = "local", feature = "remote")))]
compile_error!("no transport: build with the feature `local` or `remote`");

/// lightbox: keeps the screenshots AI agents render, every version of each, for a person to review.
///
/// Every command prints one JSON object on stdout. A refused command prints `{"error": "…", "faults": [{"code", "message", "fix"}]}` and exits non-zero; its codes:
///
/// {table:refusal}
///
/// A `review` that waited its `--timeout` exits {const:TIMED_OUT}, `timed_out`, in that shape.
///
/// A command the runtime refused exits 1, its codes:
///
/// {table:runtime_refusal}
///
/// Run `lightbox <command> --help` before a command's first run; start with `lightbox doctor`.
#[derive(Parser)]
#[command(name = "lightbox", version = VERSION)]
#[command(verbatim_doc_comment, disable_help_subcommand = true)]
struct Cli {
    #[command(flatten)]
    global: Global,
    #[command(subcommand)]
    command: Command,
}

/// The flags every command takes.
#[derive(clap::Args)]
struct Global {
    #[cfg(feature = "local")]
    #[command(flatten)]
    db: agent_help::Db,
    /// The server to run the command on, such as `http://127.0.0.1:7878`, instead of in this process; else the environment variable the manual names here.
    #[cfg(feature = "remote")]
    #[arg(long, global = true, env = SERVER, value_name = "URL", verbatim_doc_comment)]
    server: Option<String>,
}

/// The flag of a run that drew part of its suite.
#[derive(clap::Args)]
struct Partial {
    /// The run drew only part of its suite: a picture it lacks is not deleted.
    #[arg(long, verbatim_doc_comment)]
    partial: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Reads everything lightbox needs, changes nothing, and names the fix of each finding.
    ///
    /// It reads the machine `handle` runs on. It answers `{"findings": [{"finding": "…", "fix": "…"}]}`, an empty list when all is well, and exits 0 either way.
    ///
    /// It answers the LaunchAgent that runs `serve` (`lightbox install`) too, `"agent": {"plist": "<path>", "installed": <bool>, "loaded": <bool>, "url": "http://127.0.0.1:<port>" | null, "answers": <bool>, "factorium": "<path>" | null}`: whether its plist is there, launchd has it loaded in `user/<UID>`, `serve` answers its health check at the port its plist gives it (else at `DEV_PORT_BASE` plus 95), and where the plist's `PATH` finds `factorium`, which delivers each review. One installed and not loaded, loaded and not answering, or whose `PATH` finds no `factorium`, is a finding; one not installed is not, the person's choice.
    ///
    /// With them it answers what the store holds, `"store": {"tables": {"<table>": <rows>, …}, "blobs": <n>, "blob_bytes": <n>}`: the rows of each table, and the images' blobs beside the store, each content once, and the bytes they take. It opens the store, migrating it, and reads it: a store it cannot is a finding, and `"store"` is null. Each image whose variant sets, as its latest {const:RECENT} batches a manifest named it in recorded them, move from one set to another at least twice is a finding naming its project, its path and those sets: two pictures share its path, and each `add` of one is a `clash` with the other (`lightbox add --help`).
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Doctor,
    /// Works with the store.
    #[command(
        subcommand,
        next_help_heading = "Run by the agent",
        verbatim_doc_comment
    )]
    Db(DbCommand),
    /// Answers what the store's writes changed after a cursor, oldest first, and the cursor to pass next: a stream with `--follow`.
    ///
    /// It answers `{"changes": [{"cursor", "at", "kind", "id", "from", "to"}, …], "cursor": "<cursor>"}`: each change is what one write did to one thing, `from` and `to` its JSON before and after, `null` for one created. The kinds: `batch` (one `add` made it; `review` marks it `awaited`; `inbox`, `alignment`, `deleted` and a project's pages mark it `landed`), `version` (an image's version a batch made, new or changed), `review` (opened by `review`, submitted, delivered, its summary read or done), `verdict` (a review's verdict on a version, `<review>:<version>` its id, marked done with its comments or its review's summary), `comment` (made, read by `feedback`, marked done), `text` (a text item `add-text` added), `text_verdict` (a review's verdict on a text item, the item's id its id, read by `feedback`, marked done) `look` (the person looked at an image, the image's id its id, `lightbox look`) and `settings` (the languages, the width and the appearance the person chose, `lightbox languages`, `lightbox display`). A `--dry-run` and a write that left a thing as it was change nothing. `db export` answers the cursor of what it read: `--since` it answers every write after that read, once. A cursor older than the changes the store keeps, 7 days, is refused `cursor_expired`: read the store whole again. With `--follow` it prints each change as `{"event": <change>}` as its write commits, until its reader closes it (`| head -1`) or `--limit` were printed, then the cursor past them (`agent-cli help database`). It reads the store of the machine `handle` runs on.
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Changes(ChangesCommand),
    /// Adds the images under the paths to the store as one batch: a write.
    ///
    /// It takes image files (png, jpg, jpeg, webp, gif) and directories, every image under them but in `.git`. Each image is known by its project, its repo's `origin` URL without scheme, user, port or `.git` (`git@host:a/b.git` and `https://host/a/b` are both `host/a/b`), so every worktree of a repo shares one history, and by its path from the repo's root. The batch records the worktree, its branch and commit, whether it has changes not committed (what `git status` lists, ignored files aside, but for the paths given and what is under them; such a batch never lands, `lightbox inbox --help`), the time and `--submitter`, and sends the commits its HEAD descends from, at most {const:ANCESTORS}. Each image is measured against the version its own code descends from: the one the latest batch at one of those commits saw; with none, the one the latest batch of the same worktree and branch saw; with none, the image's latest version. Another branch's or worktree's pictures never count. `changed` means its content differs from that version's, and makes a new version, numbered after the image's latest; `unchanged` means it is that version's, and makes none. An image is one variant set: a picture a manifest names (below) whose variant set differs from the one the version it is measured against was rendered in, as the latest batch that saw that version recorded it, is `clash`, two pictures sharing one path, not a change; its content differs, so it makes a new version as `changed` does. Only a picture a manifest named both then and now can be one. A renderer that writes two variant sets at one path makes every add of either a clash: give each its own path. Each version's bytes are kept once, by their sha256, in `blobs/` beside the store, written before the rows that point at them.
    ///
    /// A directory given is a whole run of it: the batch speaks for every picture known under it, at any depth, and one the batch lacks is deleted as of it, once the batch lands (`lightbox deleted --help`). So give the directory one suite writes, never one it shares with another, and empty it before the run. A file given alone speaks only for itself and deletes nothing. A run that drew only part of its suite says so with `--partial`, and deletes nothing.
    ///
    /// What each picture shows its renderer says in a manifest, a file `lightbox.json` in the images' directory or in one above it up to the repo's root, which the render test writes from its own declarations of what it renders, never by hand: `{"kind": "lightbox.manifest", "version": 1, "images": {"<path from the manifest's directory>": {"screen": "<name>", "state": "<name>", "variants": {"<dimension>": "<value>", …}, "scale": <n>}}}`. `screen` is the screen the picture shows, such as `people`; `state` that screen's state, such as `failed-move-out`; `variants` each dimension it was rendered in, by name, such as `{"language": "ar", "size": "smallest", "appearance": "dark", "text": "ax5"}`, left out or empty for none; `width` as `wide` or `narrow` and `appearance` as `light` or `dark` are what the person switches between (`lightbox display --help`). `scale` is the pixels it was rendered at to a point, the device scale factor, such as `3` for an iPhone's or `2` for a Retina Mac's, a whole number of 1 or more, 1 when left out; the pages draw the picture at its pixels over its scale, the size it has on its screen. A manifest names an image by its path from the manifest's own directory, `/` between its parts (`ar/people-failed-move-out.png`); an image is named by one manifest at most, and a name of an image not added is left alone. `add` sends each image's screen, state and variant with it, and the store records them; the batch's page groups those pictures by screen, then state (`lightbox serve --help`), and an image no manifest names is recorded and grouped by its directory, as without one.
    ///
    /// The app's business flows, the screens a user walks through in order, its repo declares in one file, `lightbox.flows.json` at the root of the worktree, which `add` reads, never writes: `{"kind": "lightbox.flows", "version": 1, "flows": [{"name": "<flow>", "description": "<one line>", "steps": [{"name": "<step>", "description": "<one line>", "screen": "<name>", "state": "<name>"}, …]}, …]}`. Each flow is what a user does, in the app's own words, such as `{"name": "Move out", "description": "A tenant gives notice and leaves the flat"}`; its `steps`, at least one, in the order the user meets them, each a screen state as the manifests name it (`screen` and `state` above), with a name and a one-line description of its own. A step may name a screen state no test renders yet. Flows are listed in the order the page shows them, each by a name of its own; every name, description, screen and state is one line, not empty. `add` sends the flows with the batch, and the store keeps them as of that batch; a repo without the file sends none, and its batch's page is as it was. The batch's page opens with them (`lightbox serve --help`).
    ///
    /// It answers `{"batch": <id>, "project": "<host/owner/repo>", "images": [{"path": "<from the repo's root>", "outcome": "new" | "changed" | "unchanged" | "clash", "version": <n>, "against": <n> | null, "sha256": "…", "width": <px>, "height": <px>, "clash": {"against": {"<dimension>": "<value>", …}, "variants": {…}}}]}`, `version` the one the batch saw, `against` the one it was measured against, null for a new image; `clash`, only with that outcome, the variant set `against` was rendered in and the picture's own. `"aligned": ["<path>", …]`, left out for none, names each picture that was aligned with the person (`lightbox alignment --help`) and that this batch changed visibly, both from `against` and from the version they last looked at: unless your task asks for that change, undo it, or say in your issue that you made it. It refuses nothing and the exit code stays 0. With `--dry-run` it reads the store, writes no row and no blob, and answers what the write would, `batch` the id it would take.
    ///
    /// It refuses, naming each file, files in no git repo (`not_in_repo`) or in a repo without `origin` (`no_origin`), images of more than one worktree (`many_worktrees`), paths that are not there or not images (`not_an_image`), none at all (`no_images`), a file whose header is not an image's (`bad_image`), and a manifest that does not parse, is of another kind or version, leaves a screen, a state or a variant's dimension or value empty, gives a scale of 0, or names an image another manifest names too (`bad_manifest`), and a flow file that does not parse, is of another kind or version, names a flow twice, has a flow with no step, or leaves a name, description, screen or state empty or of more than one line (`bad_flows`). Each image is at most 256 MiB; sent to a server, a batch is at most {const:IMAGES} images and 256 MiB all together (`too_large`).
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Add {
        /// The image files, and the directories that hold them.
        #[arg(required = true, verbatim_doc_comment)]
        paths: Vec<PathBuf>,
        /// Who submits the batch, such as the agent or the render test; else the environment variable the manual names here, else the user's name.
        #[arg(long, env = "LIGHTBOX_SUBMITTER", verbatim_doc_comment)]
        submitter: Option<String>,
        #[command(flatten)]
        partial: Partial,
        #[command(flatten)]
        dry_run: agent_help::DryRun,
    },
    /// Adds a text item, an expectation for the person to accept or ignore, to the store: a write (ADR 0013).
    ///
    /// A text item is what a picture cannot show: an expectation nobody agreed on yet, such as "the export says how many meals it holds", written by an agent or a tool (trot-cli's suggestions). It is the project of the repo whose worktree it is run in, known by its `origin` as `add` knows an image's, and records that worktree, its branch and commit, the time and `--submitter`. `--image` and `--version` name the one image version it is about, if any, as `add` answered them: the path from the repo's root and the version's number in that project.
    ///
    /// It waits in the person's inbox beside the pictures until a review judges it (`lightbox inbox --help`): `accept`, the expectation holds now, and its submitter turns it into a baseline of its own (a test, a render, a rule); or `ignore`, with the person's note saying why. A review that judges one is delivered as any review is (`lightbox submit --help`), and `lightbox feedback` prints its verdict under `texts`; `lightbox done --text <text>` closes it.
    ///
    /// It answers `{"text": <id>, "project": "<host/owner/repo>"}`. It refuses a `--title` empty or of more than one line (`bad_text`), a directory in no git repo (`not_in_repo`) or in a repo without `origin` (`no_origin`), and an image version the project does not hold (`not_found`); it writes nothing then.
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    AddText {
        /// What it expects, one line, such as `The export says how many meals it holds`.
        #[arg(long, verbatim_doc_comment)]
        title: String,
        /// Why, and where (the flow and step it belongs to), in Markdown.
        #[arg(long, default_value = "", verbatim_doc_comment)]
        body: String,
        /// The image it is about, by its path from the repo's root, as `lightbox add` answered it.
        #[arg(long, requires = "version", verbatim_doc_comment)]
        image: Option<String>,
        /// The version of `--image` it is about, its number as `lightbox add` answered it.
        #[arg(long, requires = "image", verbatim_doc_comment)]
        version: Option<i64>,
        /// The worktree it is of: a directory in it.
        #[arg(long, default_value = ".", verbatim_doc_comment)]
        dir: PathBuf,
        /// Who submits it, such as the agent or the tool; else the environment variable the manual names here, else the user's name.
        #[arg(long, env = "LIGHTBOX_SUBMITTER", verbatim_doc_comment)]
        submitter: Option<String>,
    },
    /// Adds the images as one batch, opens its page for the person to review, waits until they submit the review, and prints its feedback: a write.
    ///
    /// It adds the paths as `lightbox add` does, and opens a review of that batch, which the person submits on the batch's page. It shows that page as `lightbox open --batch` does, in Orca when `orca` is on the `PATH`: the server's page with `--server`, else `serve`'s at `DEV_PORT_BASE` plus 95, refused when nothing answers there (`not_serving`) or with no port base (`no_port`), before anything is added. Before it waits it writes one JSON line on stderr, `{"waiting": <review>, "batch": <id>, "url": "<page>", "orca": <bool>}`.
    ///
    /// Once the person submits, it answers that review's unread comments and summary as `lightbox feedback <review>` does, `{"feedback": […], "summaries": […]}`, marks them read, and exits 0. Past `--timeout` it exits {const:TIMED_OUT}, `timed_out`, its error naming the review: the review stays open, and once the person submits it `lightbox feedback <review>` prints it. Such a review, and any other of its batch, is never delivered as an issue.
    ///
    /// It refuses what `add` refuses, as `add` does, and a `--timeout` that is not a whole number of seconds, minutes or hours (`usage`).
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Review {
        /// The image files, and the directories that hold them.
        #[arg(required = true, verbatim_doc_comment)]
        paths: Vec<PathBuf>,
        /// How long to wait for the person, such as `90s`, `30m` or `2h`.
        #[arg(long, default_value = "30m", verbatim_doc_comment)]
        timeout: String,
        /// Who submits the batch, such as the agent or the render test; else the environment variable the manual names here, else the user's name.
        #[arg(long, env = "LIGHTBOX_SUBMITTER", verbatim_doc_comment)]
        submitter: Option<String>,
        #[command(flatten)]
        partial: Partial,
    },
    /// Prints the unread comments, each with the file of the image it is on, and the summaries of every review, or of one, and marks them read: a write.
    ///
    /// It answers `{"feedback": [{"id": <comment>, "review": <id>, "project": "<host/owner/repo>", "path": "<from the repo's root>", "version": <n>, "file": "<absolute path>", "geometry": <geometry>, "text": "…", "verdict": "pass" | "needs_change" | null}], "summaries": [{"review": <id>, "summary": "…"}], "texts": [{"text": <id>, "review": <id>, "project": "<host/owner/repo>", "title": "…", "verdict": "accept" | "ignore", "note": "…"}]}`, the first first: `file` is the image the comment is on, at version `version`, whatever the worktree holds at `path` now: look at it to see what the comment points at. It is the store's own copy, on the machine `handle` runs on, so never change it; its name has no extension, so for a viewer that goes by one, copy it out first, `cp <file> <copy>`, the copy named with `path`'s extension. `geometry` is where on version `version` the comment is, `{"shape": "point", "x": <px>, "y": <px>}` or `{"shape": "region", "x", "y", "width", "height"}`, in the image's pixels from its top left corner; `verdict` is that version's in the review. `summaries` holds what the person said of each whole review, once per review, whether or not it has comments: a review may have a summary and no comment, and its summary is then all it says. An empty summary is not printed. `texts` holds each text item a review judged (`lightbox add-text --help`): `accept`, its expectation holds, so turn it into a baseline of your own, a test or a render; `ignore`, `note` saying why.
    ///
    /// A comment or summary it printed is read and never printed again: a second run answers `{"feedback": [], "summaries": [], "texts": []}`. Once one is dealt with, mark it done: a comment with `lightbox done <id> --note <what you did>`, a summary with `lightbox done --summary <review> --note <what you did>`, a text verdict with `lightbox done --text <text> --note <what you did>`. It refuses a review the store does not hold (`not_found`). It reads the store of the machine `handle` runs on.
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Feedback {
        /// The review whose comments to print, as `feedback` answers it; else every review's.
        #[arg(verbatim_doc_comment)]
        review: Option<i64>,
    },
    /// Marks a comment, a review's summary, or a text item's verdict done, with what the agent did about it: a write.
    ///
    /// It answers `{"id": <comment>, "state": "done", "note": "…" | null}`; with `--summary <review>`, `{"review": <id>, "state": "done", "note": "…" | null}`; with `--text <text>`, `{"text": <id>, "state": "done", "note": "…" | null}`. The desk shows each comment's state and note beside its picture, open until the person has looked at it since, and lists the picture's card under "Your comments, acted on" once the change landed (`lightbox inbox --help`). A picture marked needs change with no comment on it is done with its review's summary, whose note stands for it. Marking one again replaces its note. It refuses a comment or a submitted review the store does not hold, and a text item no review judged (`not_found`). It writes the store of the machine `handle` runs on.
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Done {
        /// The comment, its `id` in what `lightbox feedback` answered.
        #[arg(
            required_unless_present_any = ["summary", "text"],
            conflicts_with_all = ["summary", "text"],
            verbatim_doc_comment
        )]
        id: Option<i64>,
        /// The review whose summary to mark, its `review` in what `lightbox feedback` answered under `summaries`, in place of a comment.
        #[arg(long, value_name = "REVIEW", verbatim_doc_comment)]
        summary: Option<i64>,
        /// The text item whose verdict to mark, its `text` in what `lightbox feedback` answered under `texts`, in place of a comment.
        #[arg(
            long,
            value_name = "TEXT",
            conflicts_with = "summary",
            verbatim_doc_comment
        )]
        text: Option<i64>,
        /// What the agent did about it, for the person to read.
        #[arg(long, verbatim_doc_comment)]
        note: Option<String>,
    },
    /// Answers, for each project, what is there for the person: pictures to look at, text items to agree on, and the reviews agents wait on.
    ///
    /// `alignment` counts pictures by how far each agrees with the person, worked out from their looks, their comments and what changed, never set by hand. A look is a picture open large on the desk for {const:LOOK} seconds (`lightbox look --help`). With n the looks since what the person last said of a picture was done, or all of them, it is commented while a comment or needs change on it is not done, or its change has not landed; never looked at with n 0; looked at below {const:ALIGNED}; and aligned from {const:ALIGNED} on, until it differs visibly from the version last looked at, when one more look aligns it again. A change no eye sees changes nothing; another size is visible, and a change not measured yet counts as visible.
    ///
    /// `pending` and `cards` count by verdict instead: an image waits while its latest version has no verdict in a submitted review. One judged pass waits no more; one judged needs change, or commented on, waits for the image's next version. Looks do not change these. Each image counts once, whatever batches made its versions: a project's batches fold into one entry.
    ///
    /// Only landed pictures count, for either. An image's latest version here is the latest one a landed batch saw: a batch lands once its commit is reachable from its project's proving branch, as git answers it in the project's checkout, the one `factorium checkout list` names whose origin is the project's, against `refs/remotes/origin/<proving>` there. It is asked each time until it is, then kept, so a batch added before its commit landed waits from its landing on, with no other `add`; a newer version not landed neither hides nor replaces the landed one waiting. A batch rendered from a worktree with changes not committed never lands, whatever its commit (`lightbox add --help`). A project with no checkout on this host, or no proving branch there, or a host where `factorium checkout list` fails, has no landing to wait for: every batch of it counts.
    ///
    /// A picture its tests no longer draw does not wait (`lightbox deleted --help`).
    ///
    /// Only the languages chosen wait (`lightbox languages --help`): an image in a language the person did not choose does not, but a screen state drawn in none of those chosen waits by one picture, its first by variant. An image that names no language always waits; with none chosen every language does.
    ///
    /// Only the width and the appearance chosen wait (`lightbox display --help`), wide and light until the person chooses: an image in another does not, but a screen state with none in what is chosen waits by those nearest to it.
    ///
    /// It answers `{"inbox": [{"id": <project>, "project": "<host/owner/repo>", "pending": {"new": <n>, "changed": <n>, "unjudged": <n>, "text": <n>}, "since": <seconds> | null, "awaited": [{"review": <id>, "batch": <id>, "since": <seconds>}], "cards": <n>, "clashes": <n>, "alignment": {"acted": <n>, "changed": <n>, "never": <n>}, "page": "/?project=<id>"}]}`. `alignment` counts the pictures whose comments were `acted` on and not looked at since, those aligned until they `changed` visibly, and those `never` looked at. `pending` counts the images waiting, by what the latest version is measured against, its baseline as the comparison page shows it (`lightbox serve --help`): `new`, none, an image never rendered before; `changed`, a version the person passed; `unjudged`, a version nobody passed; and `text` counts the text items no review judged yet (`lightbox add-text --help`). `since` is when the image or text item waiting longest began to, an image at its first version after the latest one judged, a text item when it was added, in seconds since the epoch; null when none waits. `awaited` lists each review a `lightbox review` opened and the person has yet to submit, an agent waiting on it or past its `--timeout` reading it later, with when its batch was added. `cards` counts the project's cards on the desk with a picture waiting so, dealt by the one rule the desk deals by (`lightbox serve --help`): one per flow, one per screen in no flow and one per folder of pictures no manifest named; the desk lists the others too; `clashes` counts the pictures waiting that were a clash (`lightbox add --help`), which the desk shows apart. `page` is the path, on `serve`'s address, of the desk at the project, which `lightbox open --inbox <id>` shows: its cards, text items, clashes and awaited reviews. A project with nothing waiting, no review awaited and every count of `alignment` 0 is left out; the list puts those with a review awaited first, landed or not, then the one waiting longest. It reads the store of the machine `handle` runs on, and writes only each batch found landed, one `batch` change each (`lightbox changes --help`).
    #[command(next_help_heading = "Run by the operator", verbatim_doc_comment)]
    Inbox,
    /// Answers how far each picture of this repo agrees with the person, how often they looked at it, and what they said of it: run it before you change a screen.
    ///
    /// It is of the project of the repo whose worktree it is run in, known by its `origin` as `lightbox add` knows an image's. Give pictures or directories by their path from the repo's root, as `add` answers them, or `--screen` and `--state` as the manifest names them, to narrow it; a picture is answered when it fits all that is given.
    ///
    /// `alignment` is worked out from the person's looks and comments, as `lightbox inbox --help` says, never set. What each level means to you:
    ///
    /// - `aligned`: they looked at it {const:ALIGNED} times or more and have nothing left to say of it. Do not change it unless your task asks for it; when it changed as a side effect, say so in your issue.
    /// - `commented`: they asked for a change that is not done, or is done and has not landed. Read `comments` before you touch it, and do not undo what they ask for.
    /// - `looked`: they saw it, too few times to be aligned, or it changed visibly since (`changed`). Change it as your task needs, and keep to its `comments`.
    /// - `never`: they have not looked at it, or not since you acted on their last comment. Nothing about it is agreed but its `comments`.
    ///
    /// No level holds back a landing: land, and the person looks after.
    ///
    /// It answers `{"project": "<host/owner/repo>", "pictures": [{"path": "<from the repo's root>", "screen": "<name>" | null, "state": "<name>" | null, "variant": {"<dimension>": "<value>", …}, "version": <n>, "alignment": "never" | "looked" | "aligned" | "commented", "looks": <n>, "changed": <bool>, "comments": [{"id": <comment> | null, "review": <id>, "submitted_at": <seconds since the epoch>, "version": <n>, "geometry": <geometry> | null, "text": "…", "state": "unread" | "read" | "done", "note": "…" | null, "fresh": <bool>}]}]}`, by screen, state and variant, in every width, appearance and language, whatever the person chose to see. `screen` and `state` are null for a picture no manifest named. `version` is the latest that landed, as `lightbox inbox --help` says what lands, and the one the rest is of: a picture that never landed, or that the tests no longer draw, is left out. `looks` counts every look, also those before a comment. `changed` is whether `version` differs visibly from the one they last looked at. `comments` holds what they said of any of its versions, the latest first: `geometry` as `lightbox feedback` answers it, `note` what the agent that marked it done said, `fresh` whether they have not looked since it was; one with `id` and `geometry` null is a needs change with no comment, `text` its review's summary. An empty `pictures` means the store holds none that fits.
    ///
    /// It marks no comment read: only `lightbox feedback` does, and that is where a comment is acted on. It refuses a directory in no git repo (`not_in_repo`) or in a repo without `origin` (`no_origin`). It reads the worktree on the caller's machine and the store of the machine `handle` runs on, and writes only each batch found landed, as `lightbox inbox` does.
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Alignment {
        /// The pictures, or the directories that hold them, by their path from the repo's root; every one when none is given.
        #[arg(verbatim_doc_comment)]
        paths: Vec<String>,
        /// Only the pictures of this screen, as the manifest names it.
        #[arg(long, verbatim_doc_comment)]
        screen: Option<String>,
        /// Only the pictures of this state, as the manifest names it.
        #[arg(long, verbatim_doc_comment)]
        state: Option<String>,
    },
    /// Answers what a project's tests no longer draw: its flows, steps and pictures deleted, each with its last picture (ADR 0016).
    ///
    /// A picture is deleted when a later run of its own directory lacks it. A batch that was given a directory speaks for all of it (`lightbox add --help`): a picture known under it and absent from the batch is deleted as of that batch. Only a landed batch does, as `lightbox inbox --help` says what lands and which projects have no landing to wait for, and only of what its code had seen: the batch that last drew the picture is at a commit its own descends from, or of its worktree and branch, so a run at an older commit deletes nothing newer. A partial run, files given alone and a run of another directory delete nothing. A flow, known by its name, or a step, by its flow, screen and state, is deleted when a later landed flow file lacks it; a repo without the file declares nothing and deletes nothing, so to delete the last flow keep the file with `"flows": []`.
    ///
    /// What is deleted leaves the inbox and the project's flows page, and is listed here and on its page, `/projects/<id>/deleted` on `serve`. Nothing is removed from the store: it is read from the batches each time, and a picture or flow a landed batch holds again is back, with its history and its verdicts. A batch stored before lightbox recorded the directories speaks for the one that holds its pictures only where that is certain: its submitter drew the very same pictures again later, and no later batch drew one known there that it lacks.
    ///
    /// It answers `{"id": <project>, "project": "<host/owner/repo>", "flows": [{"whole": <bool>, "name", "description", "steps": [{"name", "description", "screen", "state", "picture": "latest" | "gap", "latest": {"batch": <id>, "variant": {…}, <picture>}}], <gone>}], "screens": [{"screen", "states": [{"state", "pictures": [{"image": <id>, "path", "variant": {…}, "version": <version>, <gone>}]}]}], "directories": [{"directory", "pictures": […]}]}`, in each list the latest dropped first. `whole` is false for a flow that stays and lost only these steps; `directories` holds the pictures no manifest named. `<gone>` is `"last": <moment>, "dropped": <moment>`: the last batch that drew or declared it, and the one that dropped it, each `{"batch": <id>, "commit": "<sha>" | null, "at": <seconds since the epoch>}`. `<version>` is the version last drawn, its number `seq`, its `sha256`, its size and its `verdict`. It refuses a project the store does not hold (`not_found`). It reads the store of the machine `handle` runs on, and writes only each batch found landed, as `lightbox inbox` does.
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Deleted {
        /// The project, `<host/owner/repo>` as `lightbox add` answered it.
        #[arg(verbatim_doc_comment)]
        project: String,
    },
    /// Answers the languages the person reads the browse pages in, and sets them when given some: a write then.
    ///
    /// Where pictures were rendered in many languages, the pages show only those the person chose, one or several side by side, and fold the others behind a button, closed until pressed. A picture's language is the dimension `language` of its variant, as its manifest says (`lightbox add --help`). A chosen language holds every narrower one: `zh` shows `zh-Hans` and `zh-Hant`, `zh-Hans` only itself. A picture that names no language is always shown, and a screen state in none of those chosen still shows one picture. A folded picture does not wait in the inbox, but for that one picture of a state in none of them (`lightbox inbox --help`).
    ///
    /// `lightbox languages zh en` chooses those, in that order, in place of any chosen before, for every project; `--every` shows every language again, as before any choice. The person chooses the same on the pages, under `Languages`. With neither it only reads.
    ///
    /// It answers `{"chosen": ["<language>", …], "offered": ["<language>", …]}`: `chosen` empty for every language; `offered` those chosen, then each other the store's pictures were rendered in, and each one's language without its script or region. It refuses what is no language tag, letters and digits with `-` between its parts (`usage`). It reads and writes the store of the machine `handle` runs on.
    #[command(next_help_heading = "Run by the operator", verbatim_doc_comment)]
    Languages {
        /// The languages to show, such as `zh en`, the first first.
        #[arg(value_name = "LANGUAGE", verbatim_doc_comment)]
        languages: Vec<String>,
        /// Show every language.
        #[arg(long, conflicts_with = "languages", verbatim_doc_comment)]
        every: bool,
    },
    /// Answers the width and the appearance the person looks at the pictures in, and sets each when given: a write then.
    ///
    /// The desk shows every project's pictures in one width, `wide` or `narrow`, and one appearance, `light` or `dark`; `wide` and `light` until the person chooses. A picture's are the dimensions `width` and `appearance` of its variant, as its manifest says (`lightbox add --help`); one that does not name a dimension, or names another value of it, is shown whatever is chosen. A picture not in what is chosen is not on the desk, is not looked at there and does not count in the inbox (`lightbox inbox --help`) until its width and appearance are chosen. A screen state with no picture in what is chosen shows, and waits by, those nearest to it, the width chosen before the appearance, marked "Only in dark". The other pages show every width and appearance, and the colours of the pages themselves never follow the choice.
    ///
    /// `lightbox display --width narrow` chooses that and leaves the appearance as it is. The person chooses the same at the top of the desk. With neither it only reads.
    ///
    /// It answers `{"width": "wide" | "narrow", "appearance": "light" | "dark"}`, as chosen now. It refuses any other value (`usage`). It reads and writes the store of the machine `handle` runs on.
    #[command(next_help_heading = "Run by the operator", verbatim_doc_comment)]
    Display {
        /// The width to show: `wide` or `narrow`.
        #[arg(long, value_parser = one_of(Width::ALL.map(Width::name), Width::named), verbatim_doc_comment)]
        width: Option<Width>,
        /// The appearance to show: `light` or `dark`.
        #[arg(long, value_parser = one_of(Appearance::ALL.map(Appearance::name), Appearance::named), verbatim_doc_comment)]
        appearance: Option<Appearance>,
    },
    /// Submits a review a person made on the browse pages: a write. The comparison and batch pages call it.
    ///
    /// It reads the review from the file `<review>`, or from stdin with `-`, one JSON object of the kind `lightbox.review`, version 1: `{"kind": "lightbox.review", "version": 1, "batch": <id> | null, "summary": "…", "images": [{"image": <id>, "version": <n>, "verdict": "pass" | "needs_change" | null, "comments": [{"geometry": <geometry>, "text": "…"}]}], "texts": [{"text": <id>, "verdict": "accept" | "ignore", "note": "…"}]}`. `batch` is the batch reviewed, null for versions or text items reviewed on their own; `texts`, which may be left out, judges each text item (`lightbox add-text --help`) once, an `ignore` with a note; each image's id and version number are those the browse pages show; a geometry is as `lightbox feedback` answers it. A version marked pass becomes its image's baseline.
    ///
    /// It answers `{"review": <id>, "comments": [<id>, …], "delivery": <delivery>}`, each comment unread until `lightbox feedback` prints it.
    ///
    /// Once the review is in the store it is delivered, on the machine `handle` runs on: its project, the origin of the first version it judges, else of the first text item, is matched against the origin of each checkout `factorium checkout list` answers (`git remote get-url origin` in its `path`), both normalized as `lightbox add` normalizes one, and the first that matches gets one issue, `factorium issue add <checkout> <title> --body-file -`, whose body only says to run `lightbox feedback <review>` and then `lightbox done` for each comment; the feedback stays in the store. Refused `maybe_duplicate`, because the checkout holds open issues workers filed lately, it is filed again with `--distinct-from "<n>: a person's review of renders in lightbox (review <id>), not a worker's finding"` for each issue the refusal lists. `<delivery>` is `{"state": "delivered", "issue": "<checkout>#<n>"}`; or `{"state": "undelivered", "reason": "…"}` when no checkout matches, or factorium is missing or fails, which the desk, the batch and the comparison pages show beside the review, with a button that runs `lightbox deliver <review>`. A review of a batch a `lightbox review` waits on goes to it, never to an issue: `{"state": "delivered", "issue": null}`. Any other review that only passes, with no comment, no summary, no needs change and no text item, asks nothing of an agent and files no issue: `{"state": "nothing_to_act_on"}`.
    ///
    /// It refuses, naming each, a batch or version the store does not hold (`not_found`), and a review that judges a version twice, judges one with neither verdict nor comment, has a comment with no text or off its image's pixels, holds no version, no text item and no summary, judges a text item twice or one a review judged before, or ignores one with no note (`bad_review`), and a text item the store does not hold (`not_found`); it writes nothing then. It reads the file on the caller's machine and writes the store of the machine `handle` runs on.
    #[command(next_help_heading = "Run by the browse pages", verbatim_doc_comment)]
    Submit {
        /// The review's file, or `-` for stdin.
        #[arg(verbatim_doc_comment)]
        review: String,
    },
    /// Delivers a submitted review again that was not delivered: a write. The desk, the batch and the comparison pages offer it beside an undelivered review's reason.
    ///
    /// It delivers the review as `lightbox submit` does, on the machine `handle` runs on, and answers `{"review": <id>, "delivery": <delivery>, "changed": <bool>}`, `<delivery>` as `submit` answers it and `changed` whether it differs from what it was. A review already delivered is left as it is, `changed` false: run again, it files no second issue; nor does one with nothing to act on file any.
    ///
    /// It refuses a review the store does not hold or holds unsubmitted (`not_found`).
    #[command(next_help_heading = "Run by the browse pages", verbatim_doc_comment)]
    Deliver {
        /// The review, its `review` in what `lightbox submit` answered.
        #[arg(verbatim_doc_comment)]
        review: i64,
    },
    /// Records that the person looked at a version of an image: a write. The desk calls it; an agent never does, its look is none.
    ///
    /// The desk sends it once a picture was open large for {const:LOOK} seconds without a break, its window in front and visible; a browser driven by automation (`navigator.webdriver`) sends none. It counts for that image alone: another width, appearance or language is an image of its own. A look within {const:SAME_LOOK} minutes of the one last counted for the image is not counted, but the version becomes the one last looked at all the same.
    ///
    /// It answers `{"image": <id>, "looks": <n>, "version": <n>}`: how many looks at the image are counted, and the version last looked at. It refuses a version the store does not hold (`not_found`). It writes the store of the machine `handle` runs on.
    #[command(next_help_heading = "Run by the browse pages", verbatim_doc_comment)]
    Look {
        /// The image, its `image` in what the desk's view answers.
        #[arg(verbatim_doc_comment)]
        image: i64,
        /// The version's number in the image's history.
        #[arg(long, value_name = "N", verbatim_doc_comment)]
        version: i64,
        /// When, in seconds since the epoch, and no later than now; now when not given.
        #[arg(long, value_name = "EPOCH", verbatim_doc_comment)]
        at: Option<i64>,
    },
    /// Serves the browse pages and every command over HTTP, on loopback only, until it is killed.
    ///
    /// It listens on 127.0.0.1 at `--port`, else at the port base `DEV_PORT_BASE` names plus 95, and refuses with neither (`no_port`); `--listen` names the whole address instead, and one that is not loopback is refused (`not_loopback`). It prints `{"serving": "http://<address>"}` once it listens.
    ///
    /// A `GET` of any path but `/healthz` and `/readyz` is a page for a person's browser, and the same path under `/api` answers its view as JSON:
    ///
    /// - `/`: the desk, one project at a time: the one last open in that browser, where the person left it; `/?project=<id>` opens that one, and an id the store does not hold the first of `"projects"`. Its JSON carries the pictures of the one project only. `"projects"` lists every project for the switcher, `{"id", "project", "name", "news": {"awaited", "texts", "acted", "changed"}}` each, by what its list begins with, then by name: `name` is the repo's alone, `owner/repo` where two share it, and `news` counts the reviews agents wait on, the text items, the pictures whose comments were acted on and not looked at since, and those changed visibly since the person looked. `"open"` is the project shown: `awaited`, the reviews agents wait on; `undelivered`, the reviews that reached nobody, with why; `texts`, the text items to agree on; `cards`; `clashes`, the pictures that are a clash (`lightbox add --help`), each with its `variants`, the `against` variant set and `since`; and `deleted`, the count of `/projects/<id>/deleted`. `"said"` names each level and mark in words, `"languages"` and `"display"` are what is chosen.
    ///
    ///   Every flow of the latest landed batch that declared any is a card, also one no test draws, then every screen no flow has a step on, then every folder of pictures no manifest named. A state that is no step lies under the first step on its screen of the first flow with one. Cards are listed by `group`, the first that fits: `acted` ("Your comments, acted on"), `changed` ("Changed since you looked"), `never` ("Never looked at"), `looked` ("Looked at") and `aligned`, folded; in the flow file's order within one. A comment acted on or a change counts in any state; never looked at and aligned only by each step's main picture, and a step no test draws holds no card back. `telling` names the picture that put the card in its group (`step`, `state`, `picture`, from 0, and the `area` that changed): the list shows it and the card opens on it. Each card has its `key` (`<kind>:<name>`), `kind` (`flow`, `screen`, `directory`), `name`, `description` and `steps`, each with its `number` in a flow, `name`, `description`, `gap` when no test draws it, and `states`, its own first; each state its name in words, `only`, the width or the appearance not chosen it is only drawn in, its `pictures`, the one shown first, and its `folded`, those in a language not chosen; each picture its `image`, `path`, `variant`, `version`, `baseline` and `alignment` (`{"level", "mark", "looks", "comments"}`, as `lightbox inbox --help` says), `looked`, what that is once looked at now, and, when it changed since the person looked, `said` ("2.8% changed") and the box it changed in, `outline`. Here the baseline is the version the person last looked at; with none, the one before.
    ///
    ///   The page: the switcher over the list; beside it the card, its steps as a strip, the step's picture as wide as fits with its change outlined, and beside that its alignment, its description, what the person said of it with each note, its other states, its other variants and its versions, any of which may be chosen to compare with. It is commented on in place, and the comments, of every project, are sent together, one review per batch, each delivered as `lightbox submit --help` says. A text item is accepted, or ignored with a note. No picture is passed there: a verdict is given only on the page of a batch whose review an agent waits on. Nothing in the list moves until the page is loaded again. Keys, each named on its button: left and right a step, up and down a state, J and K a card, G the switcher, B the baseline side by side, H held the baseline in place. Each picture has an address, `/?project=<id>&card=<key>&step=<n>&state=<n>&variant=<n>`, from 1; with no `step`, where its card opens; the text items' key is `texts`, the clashes' `clashes`. `/projects/<id>/inbox` redirects to `/?project=<id>`.
    /// - `/projects`: every project on the machine, the latest batch first. Every page calls a project by its repo's name, `owner/repo` where two share it, and, but the desk, begins with a link back to the desk, to the card last open there.
    /// - `/projects/<id>/flows`: the app's flows (`lightbox add --help`) as the latest batch on the branch `?branch=` names, else `proving`, declared them, under `"flows"`, `"batch"` that batch, null when none declared any; each flow's `steps` in order, each with the latest picture of its screen state a batch on that branch rendered, `"picture": "latest"` and under `"latest"` one variant of the latest such batch, chosen as `/batches/<id>` says, and its `batch`; `"picture": "gap"` when none rendered it. What is deleted is left out. A person reads the whole journey without picking a batch.
    /// - `/projects/<id>/deleted`: what its tests no longer draw, `lightbox deleted`'s answer itself. The project's page and the desk link it with its count, `"deleted": {"flows": <n>, "pictures": <n>}`, when there is any.
    /// - `/projects/<id>`: its batches, the latest first, each with how many pictures it made new, changed and saw unchanged, and `"clash"`, left out for none, how many were a clash (`lightbox add --help`), and, when a manifest named any, `"states": {"new", "changed", "unchanged"}`, the same of its screens' states. Under `"texts"`, left out for none, its text items (`lightbox add-text --help`), the latest first, each with its `title`, `body`, `submitter`, `branch`, `commit`, `created_at`, the `image` version it is about (`image`, `path`, `title`, `seq`, or null), and its `verdict` and `note`, null while it waits.
    /// - `/batches/<id>`: first the flows its repo declared, under `"flows"`, left out when it declared none: one strip per flow, its steps in order, each with its `name`, `description`, `screen` and `state`, and its picture: `"picture": "rendered"` when the batch rendered its screen state, under `"rendered"` that state as `"screens"` gives one, its `outcome` marked on the page when new or changed; else `"picture": "latest"`, under `"latest"` the project's latest picture of it up to this batch, in one variant, and its `batch`; else `"picture": "gap"`, no picture of it in the project at all. Then, under `"clashes"`, left out for none, the pictures that were a clash, apart from the others and never folded, each as `"directories"` gives an image with its `variants` and the `against` variant set, as `add` answered them. The page shows them first, under a heading of their own. Every step is shown, whatever the batch did to it. A flow's `variant` is the one most of its steps have a picture in (of those tied, the one the project's images were rendered in most, then the first); each step is shown in it where it has it, else in its representative, labelled on the page with its own variant. The page lines a strip's steps up row by row, each numbered: its name and outcome, its picture, its description and caption, each picture in one box. Then the pictures a manifest named of a screen state no step is (`lightbox add --help`) under `"screens"`, by screen, then state: each state with its `outcome`, new when each of its pictures is, unchanged when each is, else changed; its `variants`, each picture with its `variant`; and `representative`, the index of the one shown for it, the variant the project's images were rendered in most, the first of those tied. The page shows the representative, and the others in a matrix that opens on a click, each marked new, changed or unchanged. The other pictures are under `"directories"`, by directory. Only what is new or changed is shown: an unchanged picture no manifest named, and every picture of an unchanged state, are folded, shown with `?all=1`. The page takes a review of the batch: comments and one summary, and, while an agent waits on its review (`"awaited"` lists the project's batches where one does), a verdict per image, pass or needs change; and lists the reviews of it, each with where it was delivered or why not.
    /// - `/images/<id>`: every version of an image, the latest first, each with its baseline; and its `title`, what the pages call it: the flow and step it is, else its screen and state in words, as the latest manifest that named it and the flows declared beside it say; else its file's name.
    /// - `/images/<id>/versions/<n>`: version `n` beside its baseline, side by side and overlaid with the pixels that differ marked. Its `outcome` is what the batch that made it did to the image, its `title` as `/images/<id>` gives it. The baseline is the latest version marked pass before it; with none, the previous version, the one the batch that made it was measured against (`lightbox add --help`); the first version has none. Beside it, every comment on it and on the versions before it, each with its state and the agent's note; the reviews of them, each with where it was delivered or why not; and a review of it: a click on the image comments on a point, a drag on a region, with the review's summary, and a verdict as on the batch's page, submitted by `lightbox submit`. `/api/images/<id>/versions/<n>/past`, JSON alone, is what the desk reads once a picture is opened: its `versions` up to `n` and what was `said` of any of them, each the latest first.
    /// - `/reviews/<id>`: a submitted review's receipt, what the person sent as the store holds it: its `summary`, `batch` and `delivery`; under `"filed"`, left out when it became no issue, the issue's `title` and `body`; under `"images"` each version judged or commented on, with its `title`, its `verdict` in this review and its `comments`; under `"texts"` each text item judged; each comment, the summary and each text verdict with its state (`unread`, `read`, `done`) and the agent's note. The pages lay it over themselves after a submit, and from each review a batch or a comparison lists. Reading it marks nothing read: only `lightbox feedback` does.
    /// - `/blobs/<sha256>`: a version's bytes.
    /// - `/thumbnails/<sha256>/<width>`: a version's picture scaled down to `<width>` pixels, its ratio kept, as a PNG, an animation's first frame: what the pages' thumbnails show. A width but one of {const:WIDTHS} is refused, status 400. One no wider, or that cannot be decoded, is answered whole, its bytes as they are. Each is kept once drawn in `thumbnails/` beside the store, a cache: delete it at any time.
    ///
    /// - `/api/version`: `{"version": "<release>"}`, the release it runs, as `lightbox --version` names it.
    ///
    /// Each version shown beside a baseline has, under `"difference"`, how much it differs from it: `{"kind": "resized"}` for another size; `{"kind": "unseen"}` when no pixel differs visibly, no channel by more than {const:VISIBLE} of 255; else `{"kind": "seen", "pixels", "area"}`, how many differ visibly and the box `{"x", "y", "width", "height"}` that holds them, in the version's pixels, its share of the picture `pixels` over its `width` times `height`. It is left out for a version with no baseline, one that cannot be decoded, and until it is measured: `serve` measures it apart once a page shows it, and keeps it in `differences/` beside the store, a cache: delete it at any time. The pages say it beside "changed" ("2.8% changed", "Changed size", "No visible change") and outline the box over the picture, dashed, unless it covers most of it.
    ///
    /// The desk, a project's flows and a batch's page show the languages the person chose (`lightbox languages --help`), under `"languages"` as that command answers them, `offered` the project's own, left out when no picture names one. A state, a flow and a `"latest"` picture have under `"beside"` what is shown beside their one picture or variant, one for each further language chosen; a state has under `"folded"` the indices of its `variants` in no language chosen. Each is left out for none. The desk alone shows one width and one appearance, under `"display"` as `lightbox display` answers them.
    ///
    /// Anything else is a command: each `POST` of a command's `Request` to its path is answered with its `Answer`, and `lightbox help api` lists the paths. A client names its release in the header `{const:VERSION_HEADER}`, as `--server` sends it: a command from a client newer than this `serve` is refused `server_outdated`, status 409, naming both releases, never answered by its older rules; one that names none is answered.
    ///
    /// It ends on its own once the binary it was started from is replaced, as an upgrade does (`lightbox install --help`).
    #[cfg(feature = "serve")]
    #[command(next_help_heading = "Run by the operator", verbatim_doc_comment)]
    Serve {
        /// The port on 127.0.0.1 to listen on; 0 takes a free one. Else `DEV_PORT_BASE` plus 95.
        #[arg(long, conflicts_with = "listen", verbatim_doc_comment)]
        port: Option<u16>,
        /// The whole address to listen on, which must be loopback, such as `127.0.0.1:0`, in place of `--port`.
        #[arg(long, verbatim_doc_comment)]
        listen: Option<String>,
    },
    /// Installs the LaunchAgent that keeps `lightbox serve` running, and loads it; with `--off`, unloads it and removes it.
    ///
    /// It reads and writes the machine it runs on, never a server's. It writes `~/Library/LaunchAgents/orca-studio.lightbox.plist`, the agent `orca-studio.lightbox`: loaded only in the Background session, started at load and again whenever it ends, it runs this binary, by its absolute path, as `serve --port <DEV_PORT_BASE plus 95> --db <the store this run finds>`, logging to `~/Library/Logs/lightbox/serve.log`, with the `PATH` this run has (launchd's own, `/usr/bin:/bin:/usr/sbin:/sbin`, holds no Homebrew, so `serve` could not run `factorium` to deliver a review): run it from a shell whose `PATH` finds `factorium`. It boots the agent out of `user/<UID>` and waits for it to go, then bootstraps it there. Run again, it writes the plist anew and reloads it.
    ///
    /// An upgrade reaches the running `serve` with no one restarting it: it looks every {const:NOTICED} seconds whether the file at the path it was started by (the plist's; a Homebrew link moves to the new version) was replaced or is gone, and once it is, takes no new command, answers those it is answering (at most {const:DRAIN} s more), and exits; launchd starts it again at once, from the new file. So the commands are answered by the new binary within {const:NOTICED} seconds of the upgrade and that drain. Meanwhile a command from a newer client is refused `server_outdated` (`lightbox serve --help`), and `lightbox doctor` names a `serve` of another release than its own.
    ///
    /// It answers `{"label": "orca-studio.lightbox", "plist": "<path>", "installed": true, "url": "http://127.0.0.1:<port>"}`; `lightbox doctor` then says whether `serve` answers there. With `--off`, `"installed": false` and `"url": null`: the agent is booted out and its plist removed, so no boot loader starts it again; the plist is there only while the person wants it.
    ///
    /// It refuses with no port base in `DEV_PORT_BASE` (`no_port`), and when the plist cannot be written or launchctl refuses it (`install_failed`), naming launchctl's message.
    #[cfg(feature = "serve")]
    #[command(next_help_heading = "Run by the operator", verbatim_doc_comment)]
    Install {
        /// Unload the agent and remove its plist instead.
        #[arg(long, verbatim_doc_comment)]
        off: bool,
    },
    /// Opens the browse pages in Orca, else answers their address.
    ///
    /// It reads the machine it runs on: `serve` at `DEV_PORT_BASE` plus 95, as `lightbox install` runs it. It refuses when nothing answers there (`not_serving`), the fix `lightbox install`, and with no port base (`no_port`).
    ///
    /// With `orca` on the `PATH`, it runs `orca tab create --url <page>` and answers `{"url": "<page>", "orca": true, "ssh": null}`. Without it, or when it fails, it answers `{"url": "<page>", "orca": false, "ssh": "ssh -L <port>:127.0.0.1:<port> <this host>"}`: the page to open, and the line that brings it to another machine's browser. The page is the desk, `http://127.0.0.1:<port>/`; with `--batch` that batch's, `/batches/<id>`; with `--inbox` the desk at that project, `/?project=<id>`, as `lightbox inbox` answers its `page`.
    #[cfg(feature = "serve")]
    #[command(next_help_heading = "Run by the operator", verbatim_doc_comment)]
    Open {
        /// The batch whose page to open, as `lightbox add` answered it.
        #[arg(long, conflicts_with = "inbox", verbatim_doc_comment)]
        batch: Option<i64>,
        /// The project to open the desk at, its `id` in what `lightbox inbox` answered.
        #[arg(long, value_name = "PROJECT", verbatim_doc_comment)]
        inbox: Option<i64>,
    },
    /// Shows one topic of this manual, or all of it.
    ///
    /// `lightbox help all` shows the whole manual. With no topic it answers what `lightbox --help` does.
    /// `lightbox help api` lists the HTTP API: each command's path, in a build with `serve` or `remote`.
    /// `lightbox help openapi` answers it as an OpenAPI 3.1 document, its schemas derived from `Request` and `Answer`.
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Help {
        /// The topic, or `all`.
        #[arg(verbatim_doc_comment)]
        topic: Option<String>,
    },
}

#[derive(Subcommand)]
enum DbCommand {
    /// Answers the whole store as JSON.
    ///
    /// It answers `{"version": <n>, "tables": {"<table>": [{"<column>": <value>, …}, …]}, "cursor": "<cursor>"}`: `lightbox changes --since <cursor>` answers every write after this read.
    #[command(verbatim_doc_comment)]
    Export,
}

/// The manual: every command, and the refusal codes.
fn help() -> Help {
    let help = Help::new(Cli::command())
        .table::<Refusal>("refusal")
        .table::<agent_cli_runtime::Refusal>("runtime_refusal")
        .constant("TIMED_OUT", Refusal::TimedOut.exit_code().get())
        .constant("ANCESTORS", lightbox_core::ANCESTORS)
        .constant("IMAGES", lightbox_core::IMAGES)
        .constant("RECENT", lightbox_core::RECENT)
        .constant("LOOK", lightbox_core::alignment::LOOK)
        .constant("ALIGNED", lightbox_core::alignment::ALIGNED)
        .constant("SAME_LOOK", lightbox_core::alignment::SAME_LOOK / 60);
    // What `serve` and `install`, in this build only with `serve`, say.
    #[cfg(feature = "serve")]
    let help = help
        .constant("NOTICED", lightbox_core::NOTICED)
        .constant("WIDTHS", lightbox_core::thumbnail::widths(", "))
        .constant("VISIBLE", lightbox_core::difference::VISIBLE)
        .constant("DRAIN", agent_cli_runtime::serve::DRAIN.as_secs())
        .constant("VERSION_HEADER", lightbox_core::VERSION_HEADER);
    help
}

/// The HTTP API: every command's path, but those only this binary runs.
/// `add` reads its paths here and sends each image as a part `image`, a
/// file parameter only its API has.
#[cfg(any(feature = "serve", feature = "remote"))]
fn api() -> agent_cli_runtime::serve::Api {
    use agent_cli_runtime::file::FileArg;
    let image = clap::Arg::new(lightbox_core::IMAGE_PART)
        .long(lightbox_core::IMAGE_PART)
        .action(clap::ArgAction::Append)
        .value_parser(clap::value_parser!(FileArg))
        .help("Each image of the batch, one part each, in the order of the Request's images");
    // `review` sends its images as `add` does.
    let command = Cli::command()
        .mut_subcommand("add", |add| add.arg(image.clone()))
        .mut_subcommand("review", |review| review.arg(image));
    agent_cli_runtime::serve::Api::new(&command, &["help", "serve", "install", "open"])
        .streams(&["/changes"])
        .files_up_to(lightbox_core::IMAGE_LIMIT)
        .repeating(lightbox_core::IMAGE_PART, lightbox_core::IMAGES)
        .files_together_up_to(lightbox_core::IMAGE_LIMIT)
}

/// What the binary prints: Markdown help, or one JSON answer.
enum Printed {
    Help(String),
    Answer(Answer),
    /// What a stream printed line by line, or a server first: its exit code.
    Done(u8),
}

/// Runs `lightbox` with `args`, its own name first: prints its one answer on
/// stdout and returns its exit code.
pub fn main(args: impl IntoIterator<Item = OsString>) -> ExitCode {
    let (text, code) = match run(args) {
        Printed::Help(markdown) => (markdown, 0),
        Printed::Answer(answer) => (json(&answer), answer.exit_code().get()),
        Printed::Done(code) => (String::new(), code),
    };
    // A reader that closed early (a broken pipe) is a quiet end.
    let _ = write!(io::stdout().lock(), "{text}");
    ExitCode::from(code)
}

/// Parses `args` and answers them.
fn run(args: impl IntoIterator<Item = OsString>) -> Printed {
    let help = help();
    let command = match help.clap() {
        Ok(command) => command,
        Err(error) => return Printed::Answer(Answer::usage(error.to_string())),
    };
    let matches = match command.try_get_matches_from(args) {
        Ok(matches) => matches,
        // `--help` and `-h`, at any depth: clap answers from the manual.
        // `--version` and `-V`: `lightbox <version>`.
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
            ) =>
        {
            return Printed::Help(error.to_string());
        }
        Err(error) => return usage(error),
    };
    let cli = match Cli::from_arg_matches(&matches) {
        Ok(cli) => cli,
        Err(error) => return usage(error),
    };
    #[cfg(feature = "local")]
    let process = service::Process {
        db: cli.global.db.db.clone(),
    };
    // Carries a request to `handle` in this process.
    #[cfg(feature = "local")]
    let local = |request| service::answer(&process, request);
    #[cfg(not(feature = "local"))]
    let local = |_: Request| Answer::no_server();
    // Runs a stream command in this process, its lines printed as they come.
    #[cfg(feature = "local")]
    let here = |request| {
        let (input, output) = (&mut io::stdin().lock(), &mut io::stdout());
        Printed::Done(stream::here(input, output, |input, events| {
            service::handle(&process, request, input, events)
        }))
    };
    #[cfg(not(feature = "local"))]
    let here = |_: Request| Printed::Answer(Answer::no_server());
    // Runs a stream command on the server `--server` names, else `here`.
    let streamed = |request: Request| {
        #[cfg(feature = "remote")]
        if let Some(server) = &cli.global.server {
            let path = agent_cli_runtime::serve::Api::path(&matches);
            let release = [(lightbox_core::VERSION_HEADER, VERSION)];
            let output = &mut io::stdout();
            let input = io::stdin();
            return Printed::Done(stream::call_with::<_, Answer>(
                server, &path, &request, &release, input, output,
            ));
        }
        here(request)
    };
    // Carries a request to the server `--server` names, else to `local`.
    let transport = |request: Request| {
        #[cfg(feature = "remote")]
        if let Some(server) = &cli.global.server {
            let path = agent_cli_runtime::serve::Api::path(&matches);
            let release = [(lightbox_core::VERSION_HEADER, VERSION)];
            return agent_cli_runtime::serve::call_with(server, &path, &request, &release)
                .unwrap_or_else(Answer::from);
        }
        local(request)
    };
    let request = match cli.command {
        Command::Help { topic } => {
            #[cfg(any(feature = "serve", feature = "remote"))]
            match topic.as_deref() {
                Some("api") => return Printed::Help(api().markdown()),
                Some("openapi") => {
                    let own = <Refusal as agent_help::Table>::ENTRIES;
                    let openapi = api().openapi::<Request, Answer>(own);
                    return Printed::Help(format!("{openapi}\n"));
                }
                _ => {}
            }
            let markdown = match topic {
                None => help.index(),
                Some(topic) => help.topic_help(&topic),
            };
            return match markdown {
                Ok(markdown) => Printed::Help(markdown),
                Err(error) => Printed::Answer(Answer::usage(error.to_string())),
            };
        }
        Command::Doctor => Request::Doctor,
        Command::Db(DbCommand::Export) => Request::DbExport,
        Command::Changes(command) => return streamed(Request::Changes(command)),
        Command::Add {
            paths,
            submitter,
            partial: Partial { partial },
            dry_run: agent_help::DryRun { dry_run },
        } => match submit::batch(&paths, submitter_or_user(submitter), partial) {
            Ok(batch) => Request::Add { batch, dry_run },
            Err(refused) => return Printed::Answer(refused),
        },
        Command::AddText {
            title,
            body,
            image,
            version,
            dir,
            submitter,
        } => {
            let about = image
                .zip(version)
                .map(|(path, version)| lightbox_core::About { path, version });
            let item = (title, body);
            match submit::text(&dir, submitter_or_user(submitter), item, about) {
                Ok(text) => Request::AddText { text },
                Err(refused) => return Printed::Answer(refused),
            }
        }
        Command::Review {
            paths,
            timeout,
            submitter,
            partial: Partial { partial },
        } => {
            let Some(seconds) = lightbox_core::seconds(&timeout) else {
                let message = format!(
                    "--timeout {timeout} is not a whole number of seconds, minutes or hours, such as 30m"
                );
                return Printed::Answer(Answer::usage(message));
            };
            #[cfg(feature = "remote")]
            let server = cli.global.server.as_deref();
            #[cfg(not(feature = "remote"))]
            let server = None;
            let pages = match pages(server) {
                Ok(pages) => pages,
                Err(refused) => return Printed::Answer(refused),
            };
            let batch = match submit::batch(&paths, submitter_or_user(submitter), partial) {
                Ok(batch) => batch,
                Err(refused) => return Printed::Answer(refused),
            };
            let answer = review::wait(&transport, batch, &pages, (&timeout, seconds));
            return Printed::Answer(answer);
        }
        Command::Feedback { review } => Request::Feedback { review },
        Command::Done {
            id,
            summary,
            text,
            note,
        } => {
            let done = match (id, summary, text) {
                (_, Some(review), _) => Doable::Summary(review),
                (_, _, Some(text)) => Doable::Text(text),
                (Some(id), None, None) => Doable::Comment(id),
                // clap requires one of them.
                (None, None, None) => {
                    unreachable!("`done` without a comment, `--summary` or `--text`")
                }
            };
            Request::Done { done, note }
        }
        Command::Deliver { review } => Request::Deliver { review },
        Command::Inbox => Request::Inbox,
        Command::Alignment {
            paths,
            screen,
            state,
        } => match submit::project(std::path::Path::new(".")) {
            Ok(project) => Request::Alignment(lightbox_core::alignment::Asked {
                project,
                paths,
                screen,
                state,
            }),
            Err(refused) => return Printed::Answer(refused),
        },
        Command::Deleted { project } => Request::Deleted { project },
        Command::Languages { languages, every } => Request::Languages {
            choose: (every || !languages.is_empty()).then_some(languages),
        },
        Command::Display { width, appearance } => Request::Display { width, appearance },
        Command::Look { image, version, at } => Request::Look { image, version, at },
        Command::Submit { review } => {
            match agent_cli_runtime::input::read::<lightbox_core::Review>(&review) {
                Ok(review) => Request::Submit { review },
                Err(refusal) => return Printed::Answer(Answer::from(refusal)),
            }
        }
        #[cfg(feature = "serve")]
        Command::Serve { port, listen } => return serve(process.clone(), listen, port),
        #[cfg(feature = "serve")]
        Command::Install { off: true } => return Printed::Answer(service::agent::uninstall()),
        #[cfg(feature = "serve")]
        Command::Install { off: false } => return Printed::Answer(either(install(&process))),
        #[cfg(feature = "serve")]
        Command::Open { batch, inbox } => return Printed::Answer(either(open(batch, inbox))),
    };
    Printed::Answer(transport(request))
}

/// Reads a flag's value as the one of `names` it is, by `named`, and lists
/// them when it is none.
fn one_of<T: Clone + Send + Sync + 'static>(
    names: [&'static str; 2],
    named: fn(&str) -> Option<T>,
) -> impl clap::builder::TypedValueParser<Value = T> {
    use clap::builder::TypedValueParser;
    clap::builder::PossibleValuesParser::new(names)
        .try_map(move |name| named(&name).ok_or("no such value"))
}

/// Who submits a batch: `--submitter`, else the user's name.
fn submitter_or_user(submitter: Option<String>) -> String {
    let submitter = submitter.or_else(|| std::env::var("USER").ok());
    submitter.unwrap_or_else(|| String::from("unknown"))
}

/// Where the pages are, `http://<address>`: `server`'s, else those of
/// `serve` on this machine at the default port, refused when nothing
/// answers there.
fn pages(server: Option<&str>) -> Result<String, Answer> {
    if let Some(server) = server {
        return Ok(server.trim_end_matches('/').to_owned());
    }
    #[cfg(feature = "local")]
    return serving().map(lightbox_core::agent::url);
    #[cfg(not(feature = "local"))]
    Err(Answer::no_server())
}

/// Shows `url` in Orca: whether `orca` is on the `PATH` and opened it.
fn show(url: &str) -> bool {
    std::process::Command::new("orca")
        .args(["tab", "create", "--url", url])
        .output()
        .is_ok_and(|output| output.status.success())
}

/// `lightbox serve`: listens where `listen` or `port` say, and serves the
/// pages and the `handle` of this process until it is sent SIGTERM.
#[cfg(feature = "serve")]
fn serve(process: service::Process, listen: Option<String>, port: Option<u16>) -> Printed {
    let served = serve::address(listen, port).and_then(|address| serve::serve(process, address));
    match served {
        Ok(()) => Printed::Done(0),
        Err(refused) => Printed::Answer(refused),
    }
}

/// The port `serve` answers on at the default port, refused when nothing
/// does.
#[cfg(feature = "local")]
fn serving() -> Result<u16, Answer> {
    let port = default_port()?;
    if !service::agent::answers(port) {
        return Err(Answer::not_serving(&lightbox_core::agent::url(port)));
    }
    Ok(port)
}

/// The port `serve` takes with no `--port`: `DEV_PORT_BASE` plus 95.
#[cfg(feature = "local")]
fn default_port() -> Result<u16, Answer> {
    let base = std::env::var("DEV_PORT_BASE").ok();
    lightbox_core::port(base.as_deref()).ok_or_else(|| Answer::no_port(base.as_deref()))
}

/// `lightbox install`: the LaunchAgent that runs this binary's `serve` at
/// the default port, with `process`'s store.
#[cfg(feature = "serve")]
fn install(process: &service::Process) -> Result<Answer, Answer> {
    let port = default_port()?;
    // The path this binary was run by, not its target: a Homebrew link
    // outlives the version it points at.
    let program = std::env::current_exe()
        .map_err(|error| Answer::install_failed("finding this binary", &error.to_string()))?;
    // The store this run finds, named: launchd hands `serve` none of this
    // shell's environment.
    let db = service::store(process)?;
    let db = std::path::absolute(&db).unwrap_or(db);
    let args = vec![
        String::from("serve"),
        String::from("--port"),
        port.to_string(),
        String::from("--db"),
        db.to_string_lossy().into_owned(),
    ];
    Ok(service::agent::install(
        &program,
        &args,
        lightbox_core::agent::url(port),
    ))
}

/// `lightbox open`: the page of `batch`, or the desk at project `inbox`,
/// else the inbox, in Orca when it is on the `PATH`, else its address.
#[cfg(feature = "serve")]
fn open(batch: Option<i64>, inbox: Option<i64>) -> Result<Answer, Answer> {
    use lightbox_core::agent;
    let port = serving()?;
    let base = agent::url(port);
    let url = match inbox {
        Some(project) => format!("{base}{}", lightbox_core::view::inbox_page(project)),
        None => agent::page(&base, batch),
    };
    let orca = show(&url);
    let ssh = (!orca).then(|| agent::tunnel(port));
    Ok(Answer::Opened { url, orca, ssh })
}

/// A command's answer, or the refusal that stopped it.
#[cfg(feature = "serve")]
fn either(answered: Result<Answer, Answer>) -> Answer {
    answered.unwrap_or_else(|refused| refused)
}

/// The answer to arguments clap refused.
fn usage(error: clap::Error) -> Printed {
    Printed::Answer(Answer::usage(error.to_string().trim_end().to_owned()))
}

/// `answer` as one line of JSON.
fn json(answer: &Answer) -> String {
    match serde_json::to_string(answer) {
        Ok(line) => format!("{line}\n"),
        Err(error) => format!("{{\"error\": \"{error}\"}}\n"),
    }
}

#[cfg(test)]
mod tests {
    /// The one test a tool needs for its manual.
    #[test]
    fn the_manual_is_whole() {
        agent_help::check(&super::help()).unwrap();
    }

    /// clap refuses a malformed command tree here, not when a run reaches it.
    #[test]
    fn the_command_tree_is_well_formed() {
        <super::Cli as clap::CommandFactory>::command().debug_assert();
    }
}
