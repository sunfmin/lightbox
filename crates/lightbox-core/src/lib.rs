//! What `lightbox` decides: each command as data (a `Request`), what it
//! answers (an `Answer`) and why it refuses (a `Refusal`), and what an
//! image is to the store: its project, its size, and whether it makes a
//! new version. Pure: no I/O; Flux checks every function, none trusted or
//! ignored.
//! Only each type's JSON Schema, for `help openapi`, is derived where Flux
//! does not look: `schemars` unwraps a JSON literal Flux cannot prove, and
//! `verify.sh --gate` refuses any other code behind `not(flux)`.

// Flux's refinements of the standard library: without them a slice has no
// length Flux knows of. Both are empty outside Flux.
extern crate flux_alloc;
extern crate flux_core;

use agent_cli_runtime::File;
use agent_cli_runtime::changes::{self, ChangesCommand};
use agent_cli_runtime::{Outcome, Refused};
use serde::{Deserialize, Serialize};

pub mod agent;
pub mod alignment;
pub mod card;
pub mod changed;
pub mod deleted;
pub mod delivery;
pub mod described;
pub mod desk;
pub mod difference;
pub mod display;
pub mod excuse;
pub mod flow;
pub mod gap;
mod image;
pub mod language;
mod lookalike;
pub mod review;
pub mod shot;
pub mod text;
pub mod thumbnail;
pub mod view;

pub use agent::AgentReport;
pub use delivery::Delivery;
pub use display::Display;
pub use excuse::{EXCUSES, Excuse, ExcuseFile, Excuses};
pub use flow::{Declared, FLOWS, Flow, FlowFile, Step};
pub use image::{dimensions, is_image, media_type};
pub use language::Languages;
pub use review::{
    Doable, Geometry, Judged, Marked, MarkedSummary, Remark, Review, State, Submitted, Summary,
    Unread, Verdict,
};
pub use shot::{MANIFEST, Manifest, Shot};
pub use text::{About, MarkedText, Text, TextAdded, TextJudged, TextRead, TextVerdict};
pub use view::{is_page, port};

/// The binary's name, as its messages write it.
pub const BINARY: &str = "lightbox";

agent_help::binary!(BINARY);

/// The environment variable that names the server, as `--server` does.
pub const SERVER: &str = "LIGHTBOX_SERVER";

/// The release this build is, as `--version` says it: the one
/// `packaging/release.sh` stamps, `LIGHTBOX_RELEASE`, else Cargo.toml's
/// version.
pub const VERSION: &str = match option_env!("LIGHTBOX_RELEASE") {
    Some(release) => release,
    None => env!("CARGO_PKG_VERSION"),
};

/// The header a client names its release in, on each command it sends a
/// server.
pub const VERSION_HEADER: &str = "Lightbox-Version";

/// How often, in seconds, `serve` looks whether the binary it was started
/// from was replaced, an upgrade it then restarts on.
pub const NOTICED: u64 = 2;

/// The most bytes one image may be, read here or sent to a server; sent
/// to a server, the most a batch's images may be together.
pub const IMAGE_LIMIT: u64 = 256 * 1024 * 1024;

/// The most images one batch sends a server, each a part [`IMAGE_PART`]:
/// a server refuses a body of more, and of images more than [`IMAGE_LIMIT`]
/// together.
pub const IMAGES: usize = 1000;

/// The most commits `add` sends as its HEAD's ancestors: a batch at a
/// commit further back is not one its images are measured against.
pub const ANCESTORS: usize = 500;

/// The name of the multipart part each image of an `add` is sent in.
pub const IMAGE_PART: &str = "image";

/// The store's schema, as its migration steps: step `n` takes it from
/// version `n - 1` to `n`. Only ever appended: a store past a step never
/// runs it again.
pub const STEPS: &[&str] = &[
    "CREATE TABLE entry (id INTEGER PRIMARY KEY, text TEXT NOT NULL UNIQUE)",
    "DROP TABLE entry;
     CREATE TABLE projects (
         id INTEGER PRIMARY KEY,
         origin TEXT NOT NULL UNIQUE
     );
     CREATE TABLE images (
         id INTEGER PRIMARY KEY,
         project INTEGER NOT NULL REFERENCES projects (id),
         path TEXT NOT NULL,
         UNIQUE (project, path)
     );
     CREATE TABLE versions (
         id INTEGER PRIMARY KEY,
         image INTEGER NOT NULL REFERENCES images (id),
         seq INTEGER NOT NULL,
         sha256 TEXT NOT NULL,
         width INTEGER NOT NULL,
         height INTEGER NOT NULL,
         UNIQUE (image, seq)
     );
     CREATE TABLE batches (
         id INTEGER PRIMARY KEY,
         worktree TEXT NOT NULL,
         branch TEXT,
         commit_sha TEXT,
         created_at INTEGER NOT NULL,
         submitter TEXT NOT NULL
     );
     CREATE TABLE batch_images (
         batch INTEGER NOT NULL REFERENCES batches (id),
         image INTEGER NOT NULL REFERENCES images (id),
         version INTEGER NOT NULL REFERENCES versions (id),
         outcome TEXT NOT NULL CHECK (outcome IN ('new', 'changed', 'unchanged')),
         PRIMARY KEY (batch, image)
     );",
    "CREATE TABLE reviews (
         id INTEGER PRIMARY KEY,
         batch INTEGER REFERENCES batches (id),
         summary TEXT NOT NULL,
         submitted_at INTEGER NOT NULL,
         delivery TEXT NOT NULL CHECK (delivery IN ('pending', 'delivered', 'undelivered'))
     );
     CREATE TABLE verdicts (
         review INTEGER NOT NULL REFERENCES reviews (id),
         version INTEGER NOT NULL REFERENCES versions (id),
         verdict TEXT NOT NULL CHECK (verdict IN ('pass', 'needs_change')),
         PRIMARY KEY (review, version)
     );
     CREATE TABLE comments (
         id INTEGER PRIMARY KEY,
         review INTEGER NOT NULL REFERENCES reviews (id),
         version INTEGER NOT NULL REFERENCES versions (id),
         x INTEGER NOT NULL,
         y INTEGER NOT NULL,
         width INTEGER,
         height INTEGER,
         text TEXT NOT NULL,
         state TEXT NOT NULL DEFAULT 'unread' CHECK (state IN ('unread', 'read', 'done')),
         note TEXT,
         CHECK ((width IS NULL) = (height IS NULL))
     );",
    // A review delivered as a factorium issue names it; one not delivered,
    // why. A batch a `lightbox review` waits on is `awaited`: its reviews
    // go to it, never to an issue.
    "ALTER TABLE reviews ADD COLUMN issue TEXT;
     ALTER TABLE reviews ADD COLUMN reason TEXT;
     ALTER TABLE batches ADD COLUMN awaited INTEGER NOT NULL DEFAULT 0;",
    // A review `lightbox review` waits for is opened before the person
    // submits it, so a timeout can name it: not yet submitted, its batch
    // awaited. Rebuilt so `submitted_at` may be null only there.
    "CREATE TABLE reviews_next (
         id INTEGER PRIMARY KEY,
         batch INTEGER REFERENCES batches (id),
         summary TEXT NOT NULL,
         submitted_at INTEGER,
         delivery TEXT NOT NULL CHECK (delivery IN ('pending', 'delivered', 'undelivered')),
         issue TEXT,
         reason TEXT,
         CHECK (submitted_at IS NOT NULL OR (delivery = 'pending' AND batch IS NOT NULL))
     );
     INSERT INTO reviews_next (id, batch, summary, submitted_at, delivery, issue, reason)
         SELECT id, batch, summary, submitted_at, delivery, issue, reason FROM reviews;
     DROP TABLE reviews;
     ALTER TABLE reviews_next RENAME TO reviews;",
    // A review's summary is read and done on its own, as a comment is: a
    // review with no comment still reaches the agent. One whose comments
    // an agent has read already carried its summary with them.
    "ALTER TABLE reviews ADD COLUMN summary_state TEXT NOT NULL DEFAULT 'unread'
         CHECK (summary_state IN ('unread', 'read', 'done'));
     ALTER TABLE reviews ADD COLUMN summary_note TEXT;
     UPDATE reviews SET summary_state = 'read'
         WHERE EXISTS (SELECT 1 FROM comments c WHERE c.review = reviews.id AND c.state != 'unread');",
    // Each image of a batch records the version it was measured against
    // (ADR 0001, "Versions"); none for a new image. Before this step a
    // batch was measured against the image's latest version: a changed one
    // against the version before it, an unchanged one against its own.
    // Stored outcomes stay as they were.
    "ALTER TABLE batch_images ADD COLUMN against INTEGER REFERENCES versions (id);
     UPDATE batch_images SET against = CASE outcome
         WHEN 'unchanged' THEN version
         WHEN 'changed' THEN (SELECT before.id FROM versions v
             JOIN versions before ON before.image = v.image AND before.seq = v.seq - 1
             WHERE v.id = batch_images.version)
     END;
     CREATE INDEX batch_images_image ON batch_images (image, batch);",
    // What each image of a batch shows, as its renderer's manifest said:
    // its screen, its state, and its variant as a JSON object, its names
    // in order; all three null for an image no manifest named.
    "ALTER TABLE batch_images ADD COLUMN screen TEXT;
     ALTER TABLE batch_images ADD COLUMN state TEXT;
     ALTER TABLE batch_images ADD COLUMN variants TEXT;",
    // The app's flows as the batch's repo declared them then, a JSON array
    // of flows (`flow::Flow`); null for a repo that declared none.
    "ALTER TABLE batches ADD COLUMN flows TEXT;",
    // An image is one variant set (ADR 0010): a picture whose variants
    // differ from those of the version it was measured against is a
    // `clash`, two pictures at one path, not a change. Rebuilt so `outcome`
    // may be one; each changed picture stored before whose variants differ
    // from those the latest batch before it recorded of its `against` is
    // one too, as `add` decides it now.
    "CREATE TABLE batch_images_next (
         batch INTEGER NOT NULL REFERENCES batches (id),
         image INTEGER NOT NULL REFERENCES images (id),
         version INTEGER NOT NULL REFERENCES versions (id),
         outcome TEXT NOT NULL CHECK (outcome IN ('new', 'changed', 'unchanged', 'clash')),
         against INTEGER REFERENCES versions (id),
         screen TEXT,
         state TEXT,
         variants TEXT,
         PRIMARY KEY (batch, image)
     );
     INSERT INTO batch_images_next
         SELECT bi.batch, bi.image, bi.version,
             CASE WHEN bi.outcome = 'changed' AND bi.variants != (SELECT seen.variants
                 FROM batch_images seen WHERE seen.version = bi.against AND seen.batch < bi.batch
                 ORDER BY seen.batch DESC LIMIT 1)
             THEN 'clash' ELSE bi.outcome END,
             bi.against, bi.screen, bi.state, bi.variants
         FROM batch_images bi;
     DROP TABLE batch_images;
     ALTER TABLE batch_images_next RENAME TO batch_images;
     CREATE INDEX batch_images_image ON batch_images (image, batch);",
    // What the person set of the desk, one row: the languages they read
    // them in (ADR 0012), a JSON array, empty for every language.
    "CREATE TABLE settings (
         id INTEGER PRIMARY KEY CHECK (id = 1),
         languages TEXT NOT NULL
     );
     INSERT INTO settings (id, languages) VALUES (1, '[]');",
    // A text item (ADR 0013): an expectation an agent wrote, of a project,
    // about at most one version; and the one verdict a review gave it, read
    // and done as a comment is.
    "CREATE TABLE texts (
         id INTEGER PRIMARY KEY,
         project INTEGER NOT NULL REFERENCES projects (id),
         title TEXT NOT NULL,
         body TEXT NOT NULL,
         version INTEGER REFERENCES versions (id),
         worktree TEXT NOT NULL,
         branch TEXT,
         commit_sha TEXT,
         submitter TEXT NOT NULL,
         created_at INTEGER NOT NULL
     );
     CREATE TABLE text_verdicts (
         text INTEGER PRIMARY KEY REFERENCES texts (id),
         review INTEGER NOT NULL REFERENCES reviews (id),
         verdict TEXT NOT NULL CHECK (verdict IN ('accept', 'ignore')),
         note TEXT NOT NULL,
         state TEXT NOT NULL DEFAULT 'unread' CHECK (state IN ('unread', 'read', 'done')),
         done_note TEXT
     );",
    // Each version's scale, the pixels it was rendered at to a point, as
    // its manifest said; 1 for one no manifest scaled.
    "ALTER TABLE versions ADD COLUMN scale INTEGER NOT NULL DEFAULT 1;",
    // Whether a batch was rendered from a worktree with changes not
    // committed, as `add` said, and whether its commit is reachable from
    // its project's proving branch, asked until it is, then kept (ADR
    // 0011). The batches stored before are taken as clean.
    "ALTER TABLE batches ADD COLUMN dirty INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE batches ADD COLUMN landed INTEGER NOT NULL DEFAULT 0;",
    // What a batch says is gone (ADR 0016): the directories it speaks for,
    // those `add` was given, and the batches before it its code comes
    // after, each a JSON array. A batch stored before is taken to come after
    // every one before it, and to speak for the deepest directory that holds
    // its pictures, never the root, only where that is certain: a later batch of the same
    // submitter drew the very same pictures, and no later batch drew one
    // known there before it that it lacks.
    "ALTER TABLE batches ADD COLUMN directories TEXT NOT NULL DEFAULT '[]';
     ALTER TABLE batches ADD COLUMN descends TEXT NOT NULL DEFAULT '[]';
     UPDATE batches SET descends = (SELECT json_group_array(b.id) FROM batches b
         WHERE b.id < batches.id);
     WITH RECURSIVE drew AS MATERIALIZED (
         SELECT bi.batch, min(i.project) AS project, min(i.path) AS low, max(i.path) AS high,
             group_concat(bi.image ORDER BY bi.image) AS images
         FROM batch_images bi JOIN images i ON i.id = bi.image GROUP BY bi.batch
     ), cut (batch, project, high, directory) AS (
         SELECT batch, project, high, rtrim(low, replace(low, '/', '')) FROM drew
         UNION ALL
         SELECT batch, project, high, rtrim(rtrim(directory, '/'), replace(directory, '/', ''))
         FROM cut WHERE substr(high, 1, length(directory)) != directory
     ), spoke AS MATERIALIZED (
         SELECT batch, project, directory FROM cut
         WHERE directory != '' AND substr(high, 1, length(directory)) = directory
     ), known AS MATERIALIZED (
         SELECT i.id, i.project, i.path, min(bi.batch) AS first, max(bi.batch) AS last
         FROM batch_images bi JOIN images i ON i.id = bi.image GROUP BY i.id
     )
     UPDATE batches SET directories = json_array(rtrim(s.directory, '/'))
     FROM spoke s JOIN drew d ON d.batch = s.batch
     WHERE s.batch = batches.id
     AND EXISTS (SELECT 1 FROM drew again JOIN batches b ON b.id = again.batch
             WHERE again.images = d.images AND again.batch > d.batch
             AND b.submitter = batches.submitter)
     AND NOT EXISTS (SELECT 1 FROM known k
             WHERE k.project = s.project AND k.first < s.batch AND k.last > s.batch
             AND substr(k.path, 1, length(s.directory)) = s.directory
             AND NOT EXISTS (SELECT 1 FROM batch_images bi
                 WHERE bi.batch = s.batch AND bi.image = k.id));",
    // A review that only passes has `nothing_to_act_on` (ADR 0018). Rebuilt
    // so `delivery` may be it, the rows that point at a review set aside
    // meanwhile: SQLite refuses to drop a table others point into.
    "CREATE TEMP TABLE verdicts_aside AS SELECT * FROM verdicts;
     CREATE TEMP TABLE comments_aside AS SELECT * FROM comments;
     CREATE TEMP TABLE text_verdicts_aside AS SELECT * FROM text_verdicts;
     DELETE FROM verdicts;
     DELETE FROM comments;
     DELETE FROM text_verdicts;
     CREATE TABLE reviews_next (
         id INTEGER PRIMARY KEY,
         batch INTEGER REFERENCES batches (id),
         summary TEXT NOT NULL,
         submitted_at INTEGER,
         delivery TEXT NOT NULL CHECK (delivery IN
             ('pending', 'delivered', 'undelivered', 'nothing_to_act_on')),
         issue TEXT,
         reason TEXT,
         summary_state TEXT NOT NULL DEFAULT 'unread'
             CHECK (summary_state IN ('unread', 'read', 'done')),
         summary_note TEXT,
         CHECK (submitted_at IS NOT NULL OR (delivery = 'pending' AND batch IS NOT NULL))
     );
     INSERT INTO reviews_next (id, batch, summary, submitted_at, delivery, issue, reason,
             summary_state, summary_note)
         SELECT id, batch, summary, submitted_at, delivery, issue, reason,
             summary_state, summary_note FROM reviews;
     DROP TABLE reviews;
     ALTER TABLE reviews_next RENAME TO reviews;
     INSERT INTO verdicts SELECT * FROM verdicts_aside;
     INSERT INTO comments SELECT * FROM comments_aside;
     INSERT INTO text_verdicts SELECT * FROM text_verdicts_aside;
     DROP TABLE verdicts_aside;
     DROP TABLE comments_aside;
     DROP TABLE text_verdicts_aside;",
    // The width and the appearance the person looks at the pictures in (ADR
    // 0025), wide and light until they choose.
    "ALTER TABLE settings ADD COLUMN width TEXT NOT NULL DEFAULT 'wide'
         CHECK (width IN ('wide', 'narrow'));
     ALTER TABLE settings ADD COLUMN appearance TEXT NOT NULL DEFAULT 'light'
         CHECK (appearance IN ('light', 'dark'));",
    // The person's looks at each image (ADR 0026): how many are counted, the
    // version last looked at, when the last was counted, and when that
    // version was looked at.
    "CREATE TABLE looks (
         image INTEGER PRIMARY KEY REFERENCES images (id),
         count INTEGER NOT NULL CHECK (count > 0),
         version INTEGER NOT NULL REFERENCES versions (id),
         counted_at INTEGER NOT NULL,
         looked_at INTEGER NOT NULL
     );",
    // When a comment was done, and a `needs_change` with no comment beside
    // it, and how many looks at its image were counted then (ADR 0026); null
    // for one done before this step, which counts as done before any look.
    "ALTER TABLE comments ADD COLUMN done_at INTEGER;
     ALTER TABLE comments ADD COLUMN done_looks INTEGER;
     ALTER TABLE verdicts ADD COLUMN done_at INTEGER;
     ALTER TABLE verdicts ADD COLUMN done_looks INTEGER;",
    // What the commits say changed in a version (ADR 0029), a JSON array of
    // `described::Said`, empty while none does; null for one nothing is asked
    // of, each stored before this step among them. And the commits with such
    // a trailer each batch comes after, a JSON array.
    "ALTER TABLE versions ADD COLUMN texts TEXT;
     ALTER TABLE batches ADD COLUMN told TEXT NOT NULL DEFAULT '[]';",
    // The desk's own theme (ADR 0030), the system's until the person chooses.
    "ALTER TABLE settings ADD COLUMN theme TEXT NOT NULL DEFAULT 'system'
         CHECK (theme IN ('system', 'light', 'dark'));",
    // The language of the desk's own words (ADR 0031), English until the
    // person chooses.
    "ALTER TABLE settings ADD COLUMN desk_language TEXT NOT NULL DEFAULT 'en'
         CHECK (desk_language IN ('en', 'zh'));",
    // The issue a review was sent to as a comment (ADR 0033), written before
    // the comment is made: of a delivered review, the one it joined; of one
    // not delivered, one that may hold the comment, its answer not had.
    "ALTER TABLE reviews ADD COLUMN asked TEXT;",
    // The checkout a review is being filed on as a new issue (ADR 0033),
    // written before `factorium issue add`: of one not delivered, the
    // tracker may hold the issue filed for it, its answer not had.
    "ALTER TABLE reviews ADD COLUMN filing TEXT;",
    // The project a batch is of, its own: a batch that says its
    // directories are empty holds no picture to tell it by (ADR 0016).
    // Each stored before is of its pictures' project.
    "ALTER TABLE batches ADD COLUMN project INTEGER REFERENCES projects (id);
     UPDATE batches SET project = (SELECT i.project FROM batch_images bi
         JOIN images i ON i.id = bi.image WHERE bi.batch = batches.id LIMIT 1);
     CREATE INDEX batches_project ON batches (project, id);",
];

/// The store's tables, as `doctor` counts them.
pub const TABLES: &[&str] = &[
    "projects",
    "images",
    "versions",
    "batches",
    "batch_images",
    "reviews",
    "verdicts",
    "comments",
    "settings",
    "texts",
    "text_verdicts",
    "looks",
];

/// A command, as data: what the binary parsed, and the body of its HTTP call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Request {
    /// `lightbox doctor`.
    Doctor,
    /// `lightbox db export`.
    DbExport,
    /// `lightbox add <file|dir…>`: one batch, a write, only decided with
    /// `--dry-run`.
    Add { batch: Batch, dry_run: bool },
    /// `lightbox add-text`: one text item (ADR 0013), a write.
    AddText { text: Text },
    /// `lightbox submit <review>`: a review the person made, a write.
    Submit { review: Review },
    /// `lightbox feedback [<review>]`: the unread comments and summaries,
    /// of every review or of one, printed and marked read.
    Feedback { review: Option<i64> },
    /// `lightbox done <id> | --summary <review> [--note <text>]`: a
    /// comment, or a review's summary, marked done.
    Done { done: Doable, note: Option<String> },
    /// `lightbox deliver <review>`: a submitted review not yet delivered
    /// delivered again, a write.
    Deliver { review: i64 },
    /// `lightbox review <file|dir…>`, its first call: the batch added as
    /// `add` adds it, and a review of it opened that the person has yet to
    /// submit, which an agent waits for.
    Review { batch: Batch },
    /// `lightbox review`, each call after: the review `review` opened,
    /// waiting still, or once submitted its unread comments, printed and
    /// marked read as `feedback` prints them.
    Awaited { review: i64 },
    /// `lightbox inbox`: each project with something waiting for the
    /// person's verdict (ADR 0011).
    Inbox,
    /// `lightbox alignment [<path>…]`: how a project's pictures stand with
    /// the person (ADR 0027).
    Alignment(alignment::Asked),
    /// `lightbox next [--all]`: a project's gaps as tasks (ADR 0032).
    Next(gap::Asked),
    /// `lightbox deleted <project>`: what a project's tests no longer draw
    /// (ADR 0016).
    Deleted { project: String },
    /// `lightbox languages [<language>…|--every]`: the languages the person
    /// reads the desk in (ADR 0012), set to `choose` when given, a write,
    /// none of them for every language.
    Languages { choose: Option<Vec<String>> },
    /// `lightbox display [--width <width>] [--appearance <appearance>]
    /// [--theme <theme>] [--language <language>]`: the width and the
    /// appearance the person looks at the pictures in (ADR 0025) and the
    /// desk's own theme (ADR 0030) and language (ADR 0031), each set when
    /// given, a write then.
    Display {
        #[serde(default)]
        width: Option<display::Width>,
        #[serde(default)]
        appearance: Option<display::Appearance>,
        #[serde(default)]
        theme: Option<display::Theme>,
        #[serde(default)]
        language: Option<display::Language>,
    },
    /// `lightbox look <image> --version <n>`: the person looked at a version
    /// (ADR 0026), at `at` in seconds since the epoch, now without one, a
    /// write.
    Look {
        image: i64,
        version: i64,
        #[serde(default)]
        at: Option<i64>,
    },
    /// `lightbox changes`: what the store's writes changed after a cursor;
    /// a stream with `--follow`, its events the changes.
    Changes(ChangesCommand),
}

/// What one `add` submits: the worktree its images are in, and them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Batch {
    /// The worktree's root, as git names it.
    pub worktree: String,
    /// Its origin's URL, as `git remote get-url origin` answers it.
    pub origin: String,
    /// Its branch; none when its HEAD is detached.
    pub branch: Option<String>,
    /// Its HEAD's commit; none before its first.
    pub commit: Option<String>,
    /// The commits its HEAD descends from, its own first, at most
    /// [`ANCESTORS`]: the store measures each image against the latest
    /// version a batch at one of them recorded. None from a client that
    /// sends none.
    #[serde(default)]
    pub ancestors: Vec<String>,
    /// What those commits say changed in the pictures (ADR 0029), the latest
    /// first. None from a client that sends none.
    #[serde(default)]
    pub told: Vec<described::Told>,
    /// The lines [`described::TRAILER`] of those commits that git does not
    /// read as trailers, being outside a message's last paragraph: none of
    /// them is read. None from a client that sends none.
    #[serde(default)]
    pub misplaced: Vec<described::Told>,
    /// Whether its worktree had changes not committed, the images `add`
    /// was given and what is under the paths it was given aside: such a
    /// batch never lands (ADR 0011). False from a client that sends none.
    #[serde(default)]
    pub dirty: bool,
    /// The directories `add` was given, from the worktree's root, empty for
    /// the root: the batch holds every picture of each, so one known there
    /// and not in it is deleted (ADR 0016). None of a partial run, of files
    /// given alone, or from a client that sends none.
    #[serde(default)]
    pub directories: Vec<String>,
    /// Who submitted it, as `--submitter` says.
    pub submitter: String,
    /// Each image, by its path in the worktree.
    pub images: Vec<Image>,
    /// What its repo declares: its flows, which the store keeps with the
    /// batch, and what its gaps are told by. Nothing from a client that
    /// sends none.
    #[serde(flatten)]
    pub declared: Declared,
}

/// One image of a batch.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Image {
    /// Its path relative to the worktree's root, `/` between its parts.
    pub path: String,
    /// Its bytes, sent as the part `image` when served.
    pub file: File,
    /// What it shows, as a manifest beside it says; none when none names
    /// it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shot: Option<Shot>,
}

/// What a command answers: the one JSON object it prints.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum Answer {
    /// `doctor`'s answer: each finding with its fix, and what the store
    /// holds, none when it cannot be read.
    Doctor {
        findings: Vec<Finding>,
        store: Option<StoreReport>,
        agent: Box<AgentReport>,
    },
    /// `db export`'s answer: the store's version, each table's rows, and
    /// the cursor of its changes, read with them.
    Exported {
        version: serde_json::Value,
        tables: serde_json::Value,
        cursor: String,
    },
    /// `changes`'s answer: the changes after its cursor, and the next one.
    Changes(changes::Page),
    /// `add`'s answer.
    Added(Box<Added>),
    /// `submit`'s answer.
    Submitted(Submitted),
    /// `feedback`'s answer: each comment that was unread, each review's
    /// summary that was, and each text item's verdict that was.
    Feedback {
        feedback: Vec<Unread>,
        summaries: Vec<Summary>,
        #[serde(default)]
        texts: Vec<TextRead>,
    },
    /// A review an agent waits for, not yet submitted, and its batch.
    Waiting(Waiting),
    /// `done`'s answer.
    Marked(Marked),
    /// `done --summary`'s answer.
    MarkedSummary(MarkedSummary),
    /// `done --text`'s answer.
    MarkedText(MarkedText),
    /// `add-text`'s answer.
    TextAdded(TextAdded),
    /// `deliver`'s answer.
    Redelivered(delivery::Redelivered),
    /// `inbox`'s answer.
    Inbox(view::Inbox),
    /// `alignment`'s answer.
    Alignment(alignment::Pictures),
    /// `next`'s answer.
    Next(Box<gap::Next>),
    /// `deleted`'s answer.
    Deleted(deleted::Deleted),
    /// `languages`' answer.
    Languages(Languages),
    /// `display`'s answer.
    Display(Display),
    /// `look`'s answer.
    Looked(alignment::Looked),
    /// `install`'s answer: the agent's label and plist, whether it is
    /// installed now, and where `serve` answers once it runs.
    Installed {
        label: String,
        plist: String,
        installed: bool,
        url: Option<String>,
    },
    /// `open`'s answer: the page, whether Orca opened it, and else the line
    /// that brings it to another machine's browser.
    Opened {
        url: String,
        orca: bool,
        ssh: Option<String>,
    },
    /// `serve`'s first line: where it listens.
    Serving { serving: String },
    /// A refused command: what went wrong, every fault at once.
    Refused { error: String, faults: Vec<Fault> },
    /// A command the runtime refused, its codes those of the runtime's table.
    Runtime(Refused),
}

/// A review `lightbox review` opened, which the person has yet to submit:
/// its id, and the batch it is of.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Waiting {
    pub waiting: i64,
    pub batch: i64,
}

/// The seconds `text` names, such as `30m`: a whole number of seconds,
/// minutes or hours (`s`, `m`, `h`); none for anything else, for zero, and
/// past `u64::MAX`.
#[flux_rs::sig(fn(&str) -> Option<u64{s: 1 <= s}>)]
pub fn seconds(text: &str) -> Option<u64> {
    let suffixed = |unit| text.strip_suffix(unit);
    let (number, unit) = match (suffixed('s'), suffixed('m'), suffixed('h')) {
        (Some(number), _, _) => (number, 1),
        (_, Some(number), _) => (number, 60),
        (_, _, Some(number)) => (number, 3600),
        _ => return None,
    };
    // `parse` takes a sign; a timeout is digits alone.
    if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let seconds = number.parse::<u64>().ok()?.checked_mul(unit)?;
    if seconds == 0 { None } else { Some(seconds) }
}

/// The numbers of `version`, `0.1.16` as `[0, 1, 16]`; none when a part is
/// not a number.
fn release(version: &str) -> Option<Vec<u64>> {
    version.split('.').map(|part| part.parse().ok()).collect()
}

/// What a server of this release answers a command whose client named
/// itself `client` (`VERSION_HEADER`): refused when that is newer, each
/// read as dot-separated numbers, which this server would answer by its
/// older rules; none when it may answer, or a release does not read so.
pub fn outdated(client: Option<&str>) -> Option<Answer> {
    let newer = |client: &&str| matches!((release(client), release(VERSION)), (Some(client), Some(server)) if client > server);
    let client = client.filter(newer)?;
    let fault = Fault {
        code: Refusal::ServerOutdated,
        message: format!(
            "the server runs {BINARY} {VERSION}, older than this client's {client}, and would answer by its older rules"
        ),
        fix: format!(
            "a `serve` whose binary was upgraded restarts on it within {NOTICED} seconds and its drain (`{BINARY} install --help`): run the command again then; else upgrade the server's {BINARY} and restart it, `launchctl kickstart -k user/$(id -u)/{}`",
            agent::LABEL
        ),
    };
    Some(Answer::refused(vec![fault]))
}

/// What the store holds, as `doctor` reads it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct StoreReport {
    /// The rows of each table, by its name.
    pub tables: std::collections::BTreeMap<String, u64>,
    /// How many blobs there are.
    pub blobs: u64,
    /// The bytes they take.
    pub blob_bytes: u64,
}

/// `add`'s answer: the batch (with `--dry-run`, the id it would take), its
/// project, and what became of each image.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Added {
    pub batch: i64,
    pub project: String,
    pub images: Vec<Seen>,
    /// The paths of those that were aligned and that it changed visibly (ADR
    /// 0027); left out for none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aligned: Vec<String>,
    /// Each screen state, or path no manifest names, that changed visibly and
    /// no commit says how (ADR 0029); left out for none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub undescribed: Vec<String>,
    /// Each line [`described::TRAILER`] a commit holds outside its message's
    /// last paragraph, so not read as a trailer, that names one of
    /// `undescribed`; left out for none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub misplaced: Vec<described::Told>,
    /// What is missing of the project once the batch lands (ADR 0032); left
    /// out for none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gaps: Vec<gap::Gap>,
}

/// One image of a batch, as the store took it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Seen {
    pub path: String,
    pub outcome: Change,
    /// The version the batch saw: the new one, or, unchanged, the one it
    /// was measured against.
    pub version: i64,
    /// The version it was measured against: the latest a batch recorded at
    /// a commit its HEAD descends from, else the latest its worktree and
    /// branch recorded, else the image's latest; none for a new image.
    pub against: Option<i64>,
    pub sha256: String,
    pub width: u32,
    pub height: u32,
    /// With the outcome `clash`, the variant set of the version it was
    /// measured against and its own; none otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clash: Option<Clash>,
}

/// Two variant sets at one path (ADR 0010): the one the version an image
/// was measured against was rendered in, and its own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Clash {
    pub against: std::collections::BTreeMap<String, String>,
    pub variants: std::collections::BTreeMap<String, String>,
}

/// What a batch did to an image's history.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Change {
    /// Its first version.
    New,
    /// A new version: its picture differs visibly from the version it was
    /// measured against, the one its batch's code descends from.
    Changed,
    /// No version: its content is that of the version it was measured
    /// against, or no pixel of it differs visibly from that version's.
    Unchanged,
    /// A new version, as changed, of another variant set than the one the
    /// version it was measured against was rendered in: two pictures
    /// sharing one path, not a change (ADR 0010).
    Clash,
}

impl Change {
    /// How the store writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            Change::New => "new",
            Change::Changed => "changed",
            Change::Unchanged => "unchanged",
            Change::Clash => "clash",
        }
    }

    /// What the store wrote, read back; none for anything else.
    pub fn parse(text: &str) -> Option<Change> {
        match text {
            "new" => Some(Change::New),
            "changed" => Some(Change::Changed),
            "unchanged" => Some(Change::Unchanged),
            "clash" => Some(Change::Clash),
            _ => None,
        }
    }
}

/// What a batch does to an image whose content hashes to `sha256`: the
/// change, and the version the batch sees. `against` (`seq`, `sha256`) is
/// the version the batch is measured against, the one its own code
/// descends from (ADR 0001, "Versions"), none for a new image; `last` is
/// the image's latest version of any branch, 0 for none. A new version
/// only when the content differs from `against`'s and is not `unseen`, no
/// pixel of it differing visibly from `against`'s ([`difference::measure`]
/// answers [`difference::Difference::Unseen`], ADR 0034), numbered after
/// `last`; an image past `i64::MAX` versions is none. A new version of a
/// variant set `apart` from `against`'s is a clash, not a change. Flux
/// holds it to the store's numbering: versions count from 1, so the
/// version seen is 1 or past it.
#[flux_rs::sig(fn(against: Option<(i64{s: 1 <= s}, &str)>, last: i64{l: 0 <= l}, sha256: &str, apart: bool, unseen: bool) -> Option<(Change, i64{v: 1 <= v})>)]
pub fn change(
    against: Option<(i64, &str)>,
    last: i64,
    sha256: &str,
    apart: bool,
    unseen: bool,
) -> Option<(Change, i64)> {
    let changed = if apart {
        Change::Clash
    } else {
        Change::Changed
    };
    match against {
        None => Some((Change::New, next(last)?)),
        Some((seq, sha)) if sha == sha256 || unseen => Some((Change::Unchanged, seq)),
        Some(_) => Some((changed, next(last)?)),
    }
}

/// Whether a picture rendered in the variant set `variants` is apart from
/// the version it is measured against, rendered in `against`, each as
/// [`shot::variant_key`] writes it: both named by a manifest, and not the
/// same (ADR 0010). A picture no manifest named, then or now, is apart
/// from none.
pub fn apart(against: Option<&str>, variants: Option<&str>) -> bool {
    matches!((against, variants), (Some(against), Some(variants)) if against != variants)
}

/// How many of an image's latest batches [`alternates`] reads, `doctor`'s
/// window.
pub const RECENT: u32 = 10;

/// Whether an image's variant sets, as its latest batches recorded them,
/// alternate: they move from one set to another at least twice, as two
/// renderers writing one path do; one move is a renderer's change of its
/// own (ADR 0010).
pub fn alternates(sets: &[String]) -> bool {
    let mut last: Option<&String> = None;
    let mut moved = false;
    for set in sets {
        if last.is_some_and(|last| last != set) {
            if moved {
                return true;
            }
            moved = true;
        }
        last = Some(set);
    }
    false
}

/// The version after `seq`; none past `i64::MAX`.
#[flux_rs::sig(fn(seq: i64) -> Option<i64[seq + 1]>)]
fn next(seq: i64) -> Option<i64> {
    if seq < i64::MAX { Some(seq + 1) } else { None }
}

/// The project of a repo whose origin is `origin`: its URL without scheme,
/// user, port or `.git`, so `git@host:a/b.git` and `https://host/a/b` are
/// one, `host/a/b`, the host in lower case. None when nothing is left.
pub fn project(origin: &str) -> Option<String> {
    let url = origin.trim();
    let (host, path) = match url.split_once("://") {
        Some((_, rest)) => match rest.split_once('/') {
            Some((authority, path)) => (authority, path),
            None => (rest, ""),
        },
        // `user@host:path`, as scp writes it; else a path on this machine.
        None => match url.split_once(':') {
            Some((host, path)) if !host.contains('/') => (host, path),
            _ => ("", url),
        },
    };
    let host = match host.rsplit_once('@') {
        Some((_, host)) => host,
        None => host,
    };
    let host = match host.split_once(':') {
        Some((host, _)) => host,
        None => host,
    };
    let path = path.trim_matches('/');
    let path = path
        .strip_suffix(".git")
        .unwrap_or(path)
        .trim_end_matches('/');
    let project = match (host.is_empty(), path.is_empty()) {
        (true, true) => return None,
        (true, false) => format!("/{path}"),
        (false, true) => host.to_lowercase(),
        (false, false) => format!("{}/{path}", host.to_lowercase()),
    };
    Some(project)
}

/// What `doctor` found, and the line that fixes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Finding {
    pub finding: String,
    pub fix: String,
}

impl Finding {
    /// The image at `path` of `project` whose latest batches recorded the
    /// variant sets `sets`, the first first, which [`alternates`]: two
    /// pictures share its path (ADR 0010).
    pub fn alternating(project: &str, path: &str, sets: &[String]) -> Finding {
        Finding {
            finding: format!(
                "{project} {path}: its latest batches recorded the variant sets {}, in turn: two pictures share its path, and each add of one is a clash with the other",
                sets.join(", ")
            ),
            fix: String::from(
                "give each variant set a path of its own in the render test that writes the pictures and their manifest",
            ),
        }
    }
}

/// One reason a command was refused: its code, what happened, its fix.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Fault {
    pub code: Refusal,
    pub message: String,
    pub fix: String,
}

/// Why `lightbox` refused a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, agent_help::Help)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    /// The arguments do not parse: the message names what is wrong, and the command's `--help` says what it takes.
    Usage,
    /// The client build has no `handle` of its own, and no server was named: give `--server <url>` or set `LIGHTBOX_SERVER`.
    NoServer,
    /// A path given to `add` is not there, or is a file that is not an image (png, jpg, jpeg, webp, gif): give image files, or directories that hold them.
    NotAnImage,
    /// The paths given to `add` hold no image file: give the files or directories the render wrote.
    NoImages,
    /// An image is in no git repo: lightbox knows an image by its repo's origin and its path there. Add images from inside a repo's worktree.
    NotInRepo,
    /// An image's repo has no remote `origin`, which names its project: add one, `git remote add origin <url>`.
    NoOrigin,
    /// The images given to one `add` are in more than one worktree, and a batch is of one: add each worktree's images apart.
    ManyWorktrees,
    /// A file named as an image is not one lightbox can read the size of (a png, jpeg, webp or gif): render it again, or leave it out.
    BadImage,
    /// A manifest beside the images (`lightbox.json`) is not one `add` reads: it does not parse, is of another kind or version, leaves a screen, state or variant empty, gives a scale of 0, or names an image another manifest names too. Write it as `lightbox add --help` describes it.
    BadManifest,
    /// The flow file at the repo's root (`lightbox.flows.json`) is not one `add` reads: it does not parse, is of another kind or version, has a `language` that is no language tag, names a flow twice, has a flow with no step, or leaves a name, description, screen or state empty or of more than one line. Write it as `lightbox add --help` describes it.
    BadFlows,
    /// The excuse file at the repo's root (`lightbox.excuses.json`) is not one lightbox reads: it does not parse, is of another kind or version, or names a state under `no_flow`. Write it as `lightbox help flows` describes it.
    BadExcuses,
    /// `serve` was given no `--port`, or `install` or `open` ran, and `DEV_PORT_BASE` holds no port base: `serve` listens on the base plus 95. Set `DEV_PORT_BASE`, or give `serve` `--port <n>`.
    NoPort,
    /// A project, review, comment, batch or image version named is not in the store: name one `lightbox serve` shows, or one `lightbox add` or `lightbox feedback` printed.
    NotFound,
    /// A review `submit` was given cannot be taken: a version judged twice or with neither verdict nor comment, a comment with no text or off its image's pixels, or nothing at all. Judge each version once, each comment with text, on the image.
    BadReview,
    /// `open` found nothing answering where `serve` listens: install the LaunchAgent that runs it, `lightbox install`, then `lightbox doctor` says whether it answers.
    NotServing,
    /// `install` could not write the LaunchAgent's plist, or launchctl refused it: the message says which and why.
    InstallFailed,
    /// `review` waited its `--timeout` and the person did not submit the review: its exit code is its own. The review stays open; once the person submits it, `lightbox feedback <review>` prints it.
    TimedOut,
    /// The server is an older lightbox than the client that sent the command, and would answer it by older rules: its binary was upgraded and it restarts on the new one within seconds (`lightbox install --help`), or it runs a release apart from the client's. Run the command again once it restarted; `lightbox doctor` names a `serve` of another release than its own.
    ServerOutdated,
    /// A text item given to `add-text` has a title that is empty or of more than one line: give `--title` one line.
    BadText,
}

impl Refusal {
    /// The exit code a command refused for this reason exits with: never
    /// 0, which reads as an answer.
    #[flux_rs::sig(fn(Refusal) -> ExitCode{c: 1 <= c})]
    pub fn exit_code(self) -> ExitCode {
        match self {
            Refusal::Usage | Refusal::NoServer | Refusal::NoPort => ExitCode::new(2),
            Refusal::NotAnImage
            | Refusal::NoImages
            | Refusal::NotInRepo
            | Refusal::NoOrigin
            | Refusal::ManyWorktrees
            | Refusal::BadImage
            | Refusal::BadManifest
            | Refusal::BadFlows
            | Refusal::BadExcuses
            | Refusal::NotFound
            | Refusal::BadReview
            | Refusal::BadText
            | Refusal::NotServing
            | Refusal::InstallFailed
            | Refusal::ServerOutdated => ExitCode::new(1),
            Refusal::TimedOut => ExitCode::new(3),
        }
    }

    /// The HTTP status a server answers a command refused for this reason
    /// with: a 4xx, the caller's to fix, never a 2xx or a 5xx.
    #[flux_rs::sig(fn(Refusal) -> u16{s: 400 <= s && s <= 499})]
    pub fn http_status(self) -> u16 {
        // Each is the caller's to fix.
        match self {
            Refusal::NotFound => 404,
            Refusal::ServerOutdated => 409,
            _ => 400,
        }
    }
}

/// An exit code: 0 for an answer, 1 to 125 for a refusal, so it never
/// reads as a signal or a shell's own code.
#[flux_rs::refined_by(code: int)]
#[flux_rs::invariant(code <= 125)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExitCode {
    #[field(u8[code])]
    code: u8,
}

impl ExitCode {
    /// What every answer that is not a refusal exits with.
    pub const ANSWERED: ExitCode = ExitCode { code: 0 };

    /// The only way to make an exit code: Flux refuses one past 125.
    #[flux_rs::sig(fn(code: u8{code <= 125}) -> ExitCode[code])]
    pub const fn new(code: u8) -> ExitCode {
        ExitCode { code }
    }

    /// The code, for the process to exit with.
    pub fn get(self) -> u8 {
        self.code
    }

    /// The exit code another crate answered, such as the runtime's: past
    /// 125 it is 125.
    pub fn bounded(code: u8) -> ExitCode {
        if code <= 125 {
            ExitCode::new(code)
        } else {
            ExitCode::new(125)
        }
    }
}

impl Fault {
    /// A fault for `code`, its `message` and its `fix`.
    pub fn new(code: Refusal, message: String, fix: String) -> Fault {
        Fault { code, message, fix }
    }

    /// `path`, given to `add`, is not there.
    pub fn missing(path: &str) -> Fault {
        let message = format!("{path} is not there");
        Fault::new(Refusal::NotAnImage, message, fix_paths())
    }

    /// `path`, given to `add`, is a file that is not an image.
    pub fn not_an_image(path: &str) -> Fault {
        let message = format!("{path} is not an image (png, jpg, jpeg, webp, gif)");
        Fault::new(Refusal::NotAnImage, message, fix_paths())
    }

    /// The paths given to `add` hold no image.
    pub fn no_images() -> Fault {
        let message = String::from("the paths hold no image (png, jpg, jpeg, webp, gif)");
        Fault::new(Refusal::NoImages, message, fix_paths())
    }

    /// The image `path` is in no git repo.
    pub fn not_in_repo(path: &str) -> Fault {
        let message = format!("{path} is in no git repo");
        let fix = String::from("add images from inside a repo's worktree");
        Fault::new(Refusal::NotInRepo, message, fix)
    }

    /// The repo at `root`, which holds the image `path`, has no origin.
    pub fn no_origin(path: &str, root: &str) -> Fault {
        let message = format!("{path} is in the repo {root}, which has no remote origin");
        let fix = format!("git -C {} remote add origin <url>", quoted(root));
        Fault::new(Refusal::NoOrigin, message, fix)
    }

    /// The images given are in each of the worktrees `roots`.
    pub fn many_worktrees(roots: &[String]) -> Fault {
        let message = format!(
            "the images are in more than one worktree: {}",
            roots.join(", ")
        );
        let fix = format!("run `{BINARY} add` once for each worktree's images");
        Fault::new(Refusal::ManyWorktrees, message, fix)
    }

    /// The image `path` is not one whose size lightbox can read.
    pub fn bad_image(path: &str) -> Fault {
        let message = format!("{path} is not a png, jpeg, webp or gif lightbox can read");
        let fix = String::from("render it again, or leave it out");
        Fault::new(Refusal::BadImage, message, fix)
    }
}

/// The fix of a path that is not an image.
fn fix_paths() -> String {
    format!("give `{BINARY} add` image files, or directories that hold them")
}

impl Answer {
    /// The answer when the arguments did not parse: `message` says why.
    pub fn usage(message: String) -> Answer {
        let fault = Fault {
            code: Refusal::Usage,
            message,
            fix: format!("run `{BINARY} --help`, then the command with what it takes"),
        };
        Answer::refused(vec![fault])
    }

    /// `serve`'s answer with no `--port` and no port base in
    /// `DEV_PORT_BASE`, `base` what it holds.
    pub fn no_port(base: Option<&str>) -> Answer {
        let held = match base {
            Some(base) => format!("holds `{base}`, no port"),
            None => String::from("is not set"),
        };
        let fault = Fault {
            code: Refusal::NoPort,
            message: format!("no --port was given, and DEV_PORT_BASE {held}"),
            fix: format!("set DEV_PORT_BASE, or run `{BINARY} serve --port <n>`"),
        };
        Answer::refused(vec![fault])
    }

    /// `open`'s answer when nothing answers at `url`.
    pub fn not_serving(url: &str) -> Answer {
        let fault = Fault {
            code: Refusal::NotServing,
            message: format!("nothing answers at {url}"),
            fix: format!("run `{BINARY} install`, then `{BINARY} doctor`"),
        };
        Answer::refused(vec![fault])
    }

    /// `install`'s answer when `what` failed: `why` says how.
    pub fn install_failed(what: &str, why: &str) -> Answer {
        let fault = Fault {
            code: Refusal::InstallFailed,
            message: format!("{what}: {why}"),
            fix: format!(
                "fix what the message names, then run `{BINARY} install` again; `launchctl print user/$(id -u)/{}` shows the agent",
                agent::LABEL
            ),
        };
        Answer::refused(vec![fault])
    }

    /// `review`'s answer when the person did not submit `review` within
    /// `timeout`, as `--timeout` said it.
    pub fn timed_out(review: i64, timeout: &str) -> Answer {
        let fault = Fault {
            code: Refusal::TimedOut,
            message: format!("review {review} was not submitted within {timeout}"),
            fix: format!(
                "once the person submits it on its page, `{BINARY} feedback {review}` prints its feedback"
            ),
        };
        Answer::refused(vec![fault])
    }

    /// The client build's answer when no server is named: it has no
    /// `handle` of its own.
    pub fn no_server() -> Answer {
        let fault = Fault {
            code: Refusal::NoServer,
            message: String::from("this build has no handle of its own, and no server is named"),
            fix: format!("give --server <url>, or set {SERVER}"),
        };
        Answer::refused(vec![fault])
    }

    /// A refusal naming every fault at once.
    pub fn refused(faults: Vec<Fault>) -> Answer {
        let error = match (faults.len(), faults.first()) {
            (1, Some(fault)) => fault.message.clone(),
            _ => String::from("the command was refused: see each fault"),
        };
        Answer::Refused { error, faults }
    }

    /// The exit code: derived here, so a local run and a remote call exit
    /// the same.
    pub fn exit_code(&self) -> ExitCode {
        match self {
            Answer::Refused { faults, .. } => match faults.first() {
                Some(fault) => fault.code.exit_code(),
                None => ExitCode::new(1),
            },
            Answer::Runtime(refused) => ExitCode::bounded(refused.exit_code()),
            _ => ExitCode::ANSWERED,
        }
    }
}

/// What the runtime derives from an answer, derived here: a local run and a
/// served one exit the same.
impl Outcome for Answer {
    fn exit_code(&self) -> u8 {
        Answer::exit_code(self).get()
    }

    fn http_status(&self) -> u16 {
        match self {
            Answer::Refused { faults, .. } => match faults.first() {
                Some(fault) => fault.code.http_status(),
                None => 500,
            },
            Answer::Runtime(refused) => refused.http_status(),
            _ => 200,
        }
    }
}

impl From<agent_cli_runtime::Refusal> for Answer {
    fn from(refusal: agent_cli_runtime::Refusal) -> Answer {
        Answer::Runtime(refusal.into())
    }
}

impl From<Refused> for Answer {
    fn from(refused: Refused) -> Answer {
        Answer::Runtime(refused)
    }
}

impl From<changes::Page> for Answer {
    fn from(page: changes::Page) -> Answer {
        Answer::Changes(page)
    }
}

/// `text` as one word of a POSIX shell's command line: in single quotes,
/// each quote of its own written `'\''`.
pub fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}
