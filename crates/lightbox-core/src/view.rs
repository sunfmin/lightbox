//! What the browse pages show, as data: each page's JSON is one of these,
//! and its HTML is drawn from the same value. The baseline an image's
//! version is compared with is decided here.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::alignment::{Alignment, Level, Mark};
use crate::deleted::Count;
use crate::language::{Languages, speaks};
use crate::{Change, Delivery, Geometry, State, TextVerdict, Verdict};

/// The port `lightbox serve` listens on with no `--port`: `DEV_PORT_BASE`
/// (`base`) plus 95; none without a base, or past the last port.
pub fn port(base: Option<&str>) -> Option<u16> {
    let base: u16 = base?.trim().parse().ok()?;
    base.checked_add(95)
}

/// The paths the browse pages `POST` a command's `Request` to: a review
/// submitted, delivered again or undone, the languages, or the width and the
/// appearance, chosen; a picture looked at.
pub const POSTS: [&str; 6] = [
    "/api/submit",
    "/api/deliver",
    "/api/languages",
    "/api/display",
    "/api/undo",
    "/api/look",
];

/// Whether a request whose first bytes are `head` is a browser's, for the
/// pages: a `GET` or `HEAD` of any path but the load balancer's `/healthz`
/// and `/readyz`, or a `POST` to one of [`POSTS`].
/// Anything else is a command's, for the API.
pub fn is_page(head: &[u8]) -> bool {
    if let Some(path) = head.strip_prefix(b"POST ") {
        for page in POSTS {
            if posted(path, page) {
                return true;
            }
        }
        return false;
    }
    let path = match head.strip_prefix(b"GET ") {
        Some(path) => path,
        None => match head.strip_prefix(b"HEAD ") {
            Some(path) => path,
            None => return false,
        },
    };
    !path.starts_with(b"/healthz") && !path.starts_with(b"/readyz")
}

/// Whether `path`, a request line's from its path on, is `page`'s.
fn posted(path: &[u8], page: &str) -> bool {
    path.starts_with(page.as_bytes()) && matches!(path.get(page.len()), None | Some(b' ' | b'?'))
}

/// The baseline of version `seq` of an image whose versions `passed` were
/// marked pass: the latest of them before `seq`; with none, `previous`,
/// the version the batch that made it was measured against (ADR 0001,
/// "Versions"); a new image's first version has none.
#[flux_rs::sig(fn(seq: i64, previous: Option<i64>, passed: &[i64]) -> Option<i64{base: 0 < base && base < seq}>)]
pub fn baseline(seq: i64, previous: Option<i64>, passed: &[i64]) -> Option<i64> {
    let mut latest: Option<i64> = None;
    for &pass in passed {
        let later = match latest {
            Some(best) => pass > best,
            None => true,
        };
        if 0 < pass && pass < seq && later {
            latest = Some(pass);
        }
    }
    match (latest, previous) {
        (Some(pass), _) => Some(pass),
        (None, Some(previous)) if 0 < previous && previous < seq => Some(previous),
        _ => None,
    }
}

/// Why an image waits for the person's verdict (ADR 0011): what its latest
/// version, judged by no review, is measured against.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Pending {
    /// It has no baseline: an image no batch rendered before.
    New,
    /// Its baseline is a version the person passed: it differs from what
    /// they accepted.
    Changed,
    /// Its baseline is a version the person never passed: it differs from
    /// a picture nobody accepted yet.
    Unjudged,
}

/// Whether an image whose versions are `versions`, the first first, waits
/// for the person's verdict, why, and since when: it does while its latest
/// version has none, since the first of the versions after the latest one
/// judged; a version judged needs change waits for the next version.
pub fn pending(versions: &[Version]) -> Option<(Pending, i64)> {
    // Whether a version passed, and when the first version after the
    // latest one judged was made: none while the latest is judged. A loop,
    // not an iterator chain: Flux cannot check `rev().take_while()`.
    let mut passed = false;
    let mut since: Option<i64> = None;
    for version in versions {
        match version.verdict {
            Some(verdict) => {
                since = None;
                passed |= verdict == Verdict::Pass;
            }
            None if since.is_none() => since = Some(version.created_at),
            None => {}
        }
    }
    let since = since?;
    // Its baseline, as `baseline` takes it: the latest pass, every one
    // before it; else the version it was measured against.
    let why = match (passed, versions.last()?.previous) {
        (true, _) => Pending::Changed,
        (false, Some(_)) => Pending::Unjudged,
        (false, None) => Pending::New,
    };
    Some((why, since))
}

/// The path of the desk at project `id` on `serve`: what waits for the
/// person's verdict in it.
pub fn inbox_page(id: i64) -> String {
    format!("/?project={id}")
}

/// The directory of an image's `path` from its repo's root: all before its
/// last `/`, empty at the root.
pub fn directory(path: &str) -> &str {
    match path.rsplit_once('/') {
        Some((directory, _)) => directory,
        None => "",
    }
}

/// A project, as each page names it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Project {
    pub id: i64,
    /// Its origin, normalized: `host/owner/repo`.
    pub project: String,
}

/// Every project on the machine, the latest batch first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Projects {
    pub projects: Vec<ProjectRow>,
}

/// A project on the first page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectRow {
    #[serde(flatten)]
    pub project: Project,
    pub images: u32,
    pub batches: u32,
    /// When its latest batch was submitted, in seconds since the epoch.
    pub latest: Option<i64>,
}

/// A project's page: its batches, the latest first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Batches {
    pub project: Project,
    pub batches: Vec<BatchRow>,
    /// How much its Deleted page lists.
    pub deleted: Count,
    /// Its text items (ADR 0013), the latest first, each with its verdict;
    /// left out for none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub texts: Vec<TextShown>,
}

/// A batch: where it came from, and what it did to its images.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchRow {
    pub id: i64,
    pub worktree: String,
    pub branch: Option<String>,
    pub commit: Option<String>,
    /// When it was submitted, in seconds since the epoch.
    pub created_at: i64,
    pub submitter: String,
    pub new: u32,
    pub changed: u32,
    pub unchanged: u32,
    /// How many of its pictures were a clash (ADR 0010); left out for none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub clash: u32,
    /// What it did to the screens' states its pictures show, as their
    /// manifests named them (`lightbox add --help`); none when no
    /// manifest named one of its pictures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub states: Option<Tally>,
}

/// How many a batch made new, changed and saw unchanged; a clash is counted
/// apart, in [`BatchRow`]'s `clash`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tally {
    pub new: u32,
    pub changed: u32,
    pub unchanged: u32,
}

/// Whether `count` is none, a count left out of a page.
fn is_zero(count: &u32) -> bool {
    *count == 0
}

impl Tally {
    /// Whether any of what it counts waits for a verdict.
    pub fn waits(&self) -> bool {
        self.new > 0 || self.changed > 0
    }

    /// Counts one more `outcome`; a clash is none of these.
    pub fn add(&mut self, outcome: Change) {
        let count = match outcome {
            Change::New => &mut self.new,
            Change::Changed => &mut self.changed,
            Change::Unchanged => &mut self.unchanged,
            Change::Clash => return,
        };
        *count = count.saturating_add(1);
    }
}

/// A batch's page: the app's flows its repo declared, each step with its
/// picture; the other images a manifest named by screen, then state; the
/// others by directory; by default only those new or changed in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchPage {
    pub project: Project,
    pub batch: BatchRow,
    /// Whether the unchanged images are shown too.
    pub all: bool,
    /// The languages shown, and those to choose from; left out when no
    /// picture of the project names one.
    #[serde(default, skip_serializing_if = "Languages::is_empty")]
    pub languages: Languages,
    /// The flows, in the order the flow file declares them; none without
    /// one. Each step is shown whatever the batch did to it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flows: Vec<FlowShown>,
    /// The images a manifest named of a screen state no flow's step is,
    /// by screen; none when it named none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub screens: Vec<Screen>,
    /// The pictures that were a clash (ADR 0010), apart from the others and
    /// never folded: each with its variant set and that of the version it
    /// was measured against; none when none was.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clashes: Vec<Clashed>,
    /// The images no manifest named, by directory.
    pub directories: Vec<Directory>,
    /// How many unchanged images are folded away: each no manifest named,
    /// and each of a state whose every picture is unchanged; 0 with `all`.
    pub folded: u32,
    /// The reviews of it, the first first.
    pub reviews: Vec<ReviewRow>,
}

/// A project's flows page: the flows of the latest batch on `branch` that
/// declared any, each step with the latest picture of it on that branch.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectFlows {
    pub project: Project,
    /// The branch whose batches count: the lineage the page follows.
    pub branch: String,
    /// The batch whose flows are shown; none when no batch on `branch`
    /// declared any.
    pub batch: Option<i64>,
    /// As [`BatchPage`]'s.
    #[serde(default, skip_serializing_if = "Languages::is_empty")]
    pub languages: Languages,
    pub flows: Vec<FlowShown>,
}

/// One flow as a page shows it: its steps in order, each with its picture.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct FlowShown {
    pub name: String,
    pub description: String,
    /// The variant each step is shown in where it has a picture in it,
    /// the first of its [`commons`]. None when no step has a picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<BTreeMap<String, String>>,
    /// The variants its steps are shown in beside that one, the rest of
    /// its [`commons`]: one for each further language the person chose.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beside: Vec<BTreeMap<String, String>>,
    pub steps: Vec<StepShown>,
}

/// The variant most of a flow's steps have a picture in, each step's
/// `variants` counted once, of those `keep` keeps; of those tied, the one
/// most `used`, by its [`variant_key`](crate::shot::variant_key), then the
/// first; none when no step has a picture.
fn common(
    steps: &[&[Variant]],
    used: &BTreeMap<String, u32>,
    keep: impl Fn(&BTreeMap<String, String>) -> bool,
) -> Option<BTreeMap<String, String>> {
    let mut met: Vec<Met<'_>> = Vec::new();
    for (at, variants) in steps.iter().enumerate() {
        for variant in *variants {
            if keep(&variant.variant) {
                meet(&mut met, &variant.variant, at);
            }
        }
    }
    // Reversed, so the last of those tied that `max_by_key` takes is the
    // first met.
    met.iter()
        .rev()
        .max_by_key(|met| (met.steps, used.get(&met.key).copied().unwrap_or(0)))
        .map(|met| met.variant.clone())
}

/// A variant met in a flow's steps: its key, how many steps have it, and
/// the last of them counted.
struct Met<'a> {
    key: String,
    variant: &'a BTreeMap<String, String>,
    steps: u32,
    last: usize,
}

/// Counts `variant`, which step `at` has, among those `met`, once a step.
fn meet<'a>(met: &mut Vec<Met<'a>>, variant: &'a BTreeMap<String, String>, at: usize) {
    let key = crate::shot::variant_key(variant);
    match met.iter_mut().find(|met| met.key == key) {
        Some(met) if met.last != at => {
            met.steps = met.steps.saturating_add(1);
            met.last = at;
        }
        Some(_) => {}
        None => met.push(Met {
            key,
            variant,
            steps: 1,
            last: at,
        }),
    }
}

/// The variants a flow's `steps` are shown in, so its strip compares like
/// with like: the common one of each language of `chosen` a step has a
/// picture in; with none, the common one of them all.
pub fn commons(
    steps: &[&[Variant]],
    used: &BTreeMap<String, u32>,
    chosen: &[String],
) -> Vec<BTreeMap<String, String>> {
    each(chosen, |language| {
        common(steps, used, |variant| within(variant, language))
    })
}

/// What `find` finds in each language of `chosen`, in their order, each
/// once; with nothing found, what it finds in any, asked for none.
fn each<T: PartialEq>(chosen: &[String], find: impl Fn(Option<&str>) -> Option<T>) -> Vec<T> {
    let mut each = Vec::new();
    for language in chosen {
        if let Some(found) = find(Some(language))
            && !each.contains(&found)
        {
            each.push(found);
        }
    }
    if each.is_empty() {
        each.extend(find(None));
    }
    each
}

/// Whether a picture rendered in `variant` is in `language`, any for none.
fn within(variant: &BTreeMap<String, String>, language: Option<&str>) -> bool {
    language.is_none_or(|language| speaks(variant, language))
}

/// The pictures of `variants` shown for a screen state, side by side, by
/// their index: one in each language of `chosen` it has; with none, one of
/// them all, so a state is never without a picture. Each is the first in
/// one of `commons`, its flow's variants, else the one most `used`, by its
/// [`variant_key`](crate::shot::variant_key), the first of those tied.
pub fn shown(
    variants: &[Variant],
    commons: &[BTreeMap<String, String>],
    used: &BTreeMap<String, u32>,
    chosen: &[String],
) -> Vec<usize> {
    each(chosen, |language| {
        pick(variants, commons, used, |variant| within(variant, language))
    })
}

/// The one of `variants` that `keep` keeps shown, as [`shown`] says.
fn pick(
    variants: &[Variant],
    commons: &[BTreeMap<String, String>],
    used: &BTreeMap<String, u32>,
    keep: impl Fn(&BTreeMap<String, String>) -> bool,
) -> Option<usize> {
    // A loop, not `enumerate().filter().min_by_key()`: Flux cannot check it.
    let mut best: Option<(usize, (bool, Option<u32>))> = None;
    for (at, variant) in variants.iter().enumerate() {
        if !keep(&variant.variant) {
            continue;
        }
        let count = used.get(&crate::shot::variant_key(&variant.variant));
        let rank = (commons.contains(&variant.variant), count.copied());
        if best.is_none_or(|(_, highest)| rank > highest) {
            best = Some((at, rank));
        }
    }
    best.map(|(at, _)| at)
}

/// One step of a flow, its picture, and on an inbox's card the states
/// off the flow's main line folded under it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct StepShown {
    #[serde(flatten)]
    pub step: crate::Step,
    #[serde(flatten)]
    pub picture: Picture,
    /// The states of its screen no step is that lie under it
    /// ([`Home::Under`](crate::card::Home)), by name; none on a batch's
    /// page and the flows page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<ScreenState>,
}

/// A step's picture, under `"picture"`: what the batch rendered of it, the
/// latest the project has, or a gap.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(tag = "picture", rename_all = "snake_case")]
pub enum Picture {
    /// The batch rendered the step's screen state: its pictures, as a
    /// state of a screen is shown, its `outcome` what the batch did to it.
    Rendered { rendered: ScreenState },
    /// The batch did not: the latest picture of it, of the latest batch
    /// that rendered it, the one [`shown`].
    Latest { latest: Latest },
    /// No batch rendered it.
    Gap,
}

/// The latest picture of a screen state, and the batch that rendered it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Latest {
    pub batch: i64,
    #[serde(flatten)]
    pub variant: Variant,
    /// The others [`shown`] beside it, one for each further language the
    /// person chose.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beside: Vec<Variant>,
}

/// Whether some step of `flows` is the screen state `screen`, `state`.
pub fn in_flows(flows: &[crate::Flow], screen: &str, state: &str) -> bool {
    flows
        .iter()
        .flat_map(|flow| &flow.steps)
        .any(|step| step.screen == screen && step.state == state)
}

/// One screen of a batch's page, its states by name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Screen {
    pub screen: String,
    pub states: Vec<ScreenState>,
}

/// One state of a screen: each variant it was rendered in, and the one
/// shown for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct ScreenState {
    pub state: String,
    /// What the batch did to it, from what it did to each variant: new
    /// when each was new, unchanged when each was unchanged, else changed.
    pub outcome: Change,
    /// The variant shown for the state, by its index in `variants`: the
    /// first of those [`shown`].
    pub representative: usize,
    /// The others [`shown`] beside it, by their index, one for each
    /// further language the person chose.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beside: Vec<usize>,
    /// The variants folded away, by their index: in a language the person
    /// did not choose (ADR 0012).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folded: Vec<usize>,
    /// Every variant, ordered by its dimensions' values.
    pub variants: Vec<Variant>,
}

/// One picture of a state, in its variant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Variant {
    /// Its dimensions by name, such as `{"language": "ar"}`.
    pub variant: BTreeMap<String, String>,
    #[serde(flatten)]
    pub shown: Shown,
}

/// A picture that was a clash: its variant set and that of the version it
/// was measured against, as `add` answered them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clashed {
    #[serde(flatten)]
    pub clash: crate::Clash,
    #[serde(flatten)]
    pub shown: Shown,
}

/// One directory of a batch's page, its images by path.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Directory {
    /// From the repo's root, empty at the root.
    pub directory: String,
    pub images: Vec<Shown>,
}

/// An image as a batch saw it: the version it saw, and its baseline.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Shown {
    pub image: i64,
    pub path: String,
    pub outcome: Change,
    #[serde(flatten)]
    pub compared: Compared,
}

/// One version of an image.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Version {
    pub seq: i64,
    pub sha256: String,
    pub width: u32,
    pub height: u32,
    /// The pixels it was rendered at to a point (a CSS pixel), as its
    /// manifest said: a page draws it at its width and height over it.
    pub scale: u32,
    /// The batch that made it, and when.
    pub batch: i64,
    pub created_at: i64,
    /// The version that batch measured it against, by its number: the one
    /// its code descends from; none for an image's first.
    pub previous: Option<i64>,
    /// Its verdict in the latest review that judged it; none if none did.
    pub verdict: Option<Verdict>,
}

/// An image's history: every version, the latest first, each with its
/// baseline.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct History {
    pub project: Project,
    pub image: i64,
    pub path: String,
    /// What it is called ([`crate::card::title`]).
    pub title: String,
    pub versions: Vec<Compared>,
}

/// A version beside its baseline: the comparison page's, and each entry
/// of a history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Compared {
    pub version: Version,
    pub baseline: Option<Version>,
    /// How much the version differs from its baseline, and where: left out
    /// for a version with none, and until `serve` has measured it, which it
    /// does once a page shows it, apart from the page (ADR 0020).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub difference: Option<crate::difference::Difference>,
}

/// The comparison page: one version of an image beside its baseline.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comparison {
    pub project: Project,
    pub image: i64,
    pub path: String,
    /// What it is called ([`crate::card::title`]).
    pub title: String,
    /// What the batch that made the version did to the image.
    pub outcome: Change,
    #[serde(flatten)]
    pub compared: Compared,
    /// Every comment on this version and those before it, the first
    /// first, each with its state and the agent's note.
    pub comments: Vec<Comment>,
    /// The reviews that judged or commented on this version or one before
    /// it, the first first.
    pub reviews: Vec<ReviewRow>,
}

/// A comment on a version, as the comparison page and a receipt show it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    pub id: i64,
    pub review: i64,
    /// The version it is on, by its number.
    pub version: i64,
    pub geometry: Geometry,
    pub text: String,
    pub state: State,
    /// What the agent said when it marked it done.
    pub note: Option<String>,
}

/// What lies behind a picture the desk shows, read once it is opened: its
/// versions up to the one shown, and what was said of any of them, each the
/// latest first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Past {
    pub image: i64,
    pub versions: Vec<Version>,
    pub said: Vec<Remarked>,
}

/// What the person said of one version of a picture: a comment at its place,
/// or a `needs_change` with none, its text its review's summary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Remarked {
    pub review: i64,
    /// When that was submitted, in seconds since the epoch.
    pub submitted_at: i64,
    /// The version it is on, by its number.
    pub version: i64,
    pub geometry: Option<Geometry>,
    pub text: String,
    pub state: State,
    /// What the agent said when it marked it done.
    pub note: Option<String>,
    /// Whether it was done and the picture not looked at since (ADR 0026).
    pub fresh: bool,
}

/// A review as the pages list it: its summary, and where it went.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewRow {
    pub id: i64,
    pub summary: String,
    /// When it was submitted, in seconds since the epoch.
    pub submitted_at: i64,
    pub delivery: Delivery,
}

/// A submitted review's receipt: all an agent reads of it, as the store
/// holds it, and the issue it was filed as. Reading it marks nothing read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
    #[serde(flatten)]
    pub review: ReviewRow,
    /// The batch reviewed; none for a review of no batch.
    pub batch: Option<i64>,
    pub summary_state: State,
    /// What the agent said when it marked the summary done.
    pub summary_note: Option<String>,
    /// The issue's title and body; left out when it was filed as none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filed: Option<crate::delivery::Issue>,
    /// Each version judged or commented on, by path.
    pub images: Vec<ReceiptImage>,
    /// Each text item judged (ADR 0013), the first first.
    pub texts: Vec<ReceiptText>,
}

/// A version in a receipt: which it is, its picture, and what the review
/// says of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptImage {
    pub image: i64,
    pub path: String,
    /// What it is called ([`crate::card::title`]).
    pub title: String,
    pub version: i64,
    pub sha256: String,
    pub width: u32,
    pub height: u32,
    /// Its verdict in this review, whatever a later one gave.
    pub verdict: Option<Verdict>,
    /// The first first.
    pub comments: Vec<Comment>,
}

/// A text item in a receipt: its verdict with the person's note, and how
/// far the agent is with it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptText {
    pub text: i64,
    pub title: String,
    pub verdict: TextVerdict,
    pub note: String,
    pub state: State,
    /// What the agent said when it marked it done.
    pub done_note: Option<String>,
}

/// `lightbox inbox`'s answer: each project with something waiting for the
/// person (ADR 0011), those an agent waits on first, then the one waiting
/// longest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Inbox {
    pub inbox: Vec<Inboxed>,
}

/// A project in the inbox: how many of its images wait for a verdict, by
/// why, since when, the reviews agents wait on, and where it is on the desk.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Inboxed {
    #[serde(flatten)]
    pub project: Project,
    pub pending: Pendings,
    /// When the image waiting longest began to, in seconds since the
    /// epoch; none when none waits.
    pub since: Option<i64>,
    pub awaited: Vec<Awaited>,
    /// How many cards the desk shows of it: one per flow, per screen in no
    /// flow and per directory with a picture waiting.
    pub cards: u32,
    /// How many pictures waiting were a clash (ADR 0010), shown apart.
    pub clashes: u32,
    pub alignment: Alignments,
    /// The desk's path at it on `serve`, [`inbox_page`].
    pub page: String,
}

/// How many of a project's pictures, as the person chose to see them, are
/// to be looked at, by their alignment (ADR 0026).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Alignments {
    /// Those whose comments were acted on, not looked at since.
    pub acted: u32,
    /// Those aligned until they changed visibly.
    pub changed: u32,
    /// Those never looked at.
    pub never: u32,
}

impl Alignments {
    /// Counts one more picture, of `alignment`.
    pub fn add(&mut self, alignment: &Alignment) {
        let count = match (alignment.level, alignment.mark) {
            (_, Some(Mark::Acted)) => &mut self.acted,
            (_, Some(Mark::Changed)) if alignment.lapsed => &mut self.changed,
            (Level::Never, None) => &mut self.never,
            _ => return,
        };
        *count = count.saturating_add(1);
    }
}

/// How many images wait for a verdict, by [`Pending`], and how many text
/// items.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Pendings {
    pub new: u32,
    pub changed: u32,
    pub unjudged: u32,
    /// Text items no review judged yet (ADR 0013).
    pub text: u32,
}

impl Pendings {
    /// Counts one more image pending for `why`.
    pub fn add(&mut self, why: Pending) {
        let count = match why {
            Pending::New => &mut self.new,
            Pending::Changed => &mut self.changed,
            Pending::Unjudged => &mut self.unjudged,
        };
        *count = count.saturating_add(1);
    }
}

/// A review a `lightbox review` opened and the person has yet to submit
/// (ADR 0005): an agent waits on it, or did until its timeout.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Awaited {
    pub review: i64,
    pub batch: i64,
    /// When its batch was added, in seconds since the epoch.
    pub since: i64,
}

/// One card of what waits in a project: what it gathers, how many of the
/// states counted on it are new, changed, or unchanged (waiting for
/// none), and its cover.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub gathers: Gathers,
    pub tally: Tally,
    /// The state that stands for it, by its place in a flow's `steps`, a
    /// screen's `states` or a directory's `images` ([`crate::card::cover`]).
    pub cover: usize,
    /// What its press passes (ADR 0018), by state: each picture
    /// counted on it whose latest version no review judged, in the width
    /// and the appearance chosen (ADR 0025); one in a language not chosen
    /// too, which does not wait.
    pub passes: Vec<Passes>,
}

/// A version a card passes once looked through.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Passes {
    /// Its `<screen>/<state>`, else the path of a picture no manifest named.
    pub state: String,
    pub image: i64,
    /// The version shown, by its number.
    pub version: i64,
}

/// What a card gathers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gathers {
    /// A flow: every step with its latest picture, and under each the
    /// states off its main line.
    Flow { flow: FlowShown },
    /// A screen in no flow: each of its states.
    Screen { screen: Screen },
    /// A directory of pictures no manifest named: each one waiting.
    Directory { directory: Directory },
}

/// A text item as the pages show it (ADR 0013): what it says, where it
/// came from, the version it is about, and its verdict once judged.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextShown {
    pub id: i64,
    pub title: String,
    /// Markdown, shown as written.
    pub body: String,
    pub submitter: String,
    pub branch: Option<String>,
    pub commit: Option<String>,
    /// When it was added, in seconds since the epoch.
    pub created_at: i64,
    /// The image version it is about; none for none.
    pub image: Option<TextImage>,
    /// Its verdict and the person's note; none while it waits.
    pub verdict: Option<TextVerdict>,
    pub note: Option<String>,
}

/// The image version a text item is about: the image's id on the pages,
/// its path, and the version's number.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextImage {
    pub image: i64,
    pub path: String,
    /// What it is called ([`crate::card::title`]).
    pub title: String,
    pub seq: i64,
}
