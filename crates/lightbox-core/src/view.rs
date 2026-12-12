//! What the desk, and the commands that answer what it shows, are made of,
//! as data: the desk's JSON is drawn from the same values as its HTML.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::alignment::{Alignment, Level, Mark};
use crate::language::speaks;
use crate::{Delivery, Geometry, State, TextVerdict, Verdict};

#[doc = include_str!("access.md")]
#[derive(agent_help::Topic)]
#[topic(name = "access")]
pub struct Access;

/// The port `lightbox serve` listens on with no `--port`: `DEV_PORT_BASE`
/// (`base`) plus 95; none without a base, or past the last port.
pub fn port(base: Option<&str>) -> Option<u16> {
    let base: u16 = base?.trim().parse().ok()?;
    base.checked_add(95)
}

/// The paths the desk `POST`s a command's `Request` to: a review
/// submitted or delivered again, the languages, or the width and the
/// appearance, chosen; a picture looked at.
pub const POSTS: [&str; 5] = [
    "/api/submit",
    "/api/deliver",
    "/api/languages",
    "/api/display",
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

/// Whether `port` is a non-zero decimal TCP port number (digits alone).
fn is_port(port: &str) -> bool {
    if port.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    matches!(port.parse::<u16>(), Ok(number) if number > 0)
}

/// Whether `host` is a loopback `Host` header value: `127.0.0.1`, `[::1]`
/// or `localhost`, with an optional `:port`.
pub fn is_loopback_host(host: &str) -> bool {
    let (loopback, port) = if let Some(rest) = host.strip_prefix("[::1]") {
        match rest.strip_prefix(':') {
            Some(port) => (true, Some(port)),
            None => (rest.is_empty(), None),
        }
    } else {
        let (name, port) = match host.split_once(':') {
            Some((name, port)) => (name, Some(port)),
            None => (host, None),
        };
        (
            name == "127.0.0.1" || name.eq_ignore_ascii_case("localhost"),
            port,
        )
    };
    loopback
        && match port {
            Some(port) => is_port(port),
            None => true,
        }
}

/// Whether `origin` is a loopback `Origin` header value (`http://` or
/// `https://` followed by a loopback host and optional `:port`).
pub fn is_loopback_origin(origin: &str) -> bool {
    let authority = match origin.strip_prefix("http://") {
        Some(rest) => rest,
        None => match origin.strip_prefix("https://") {
            Some(rest) => rest,
            None => return false,
        },
    };
    is_loopback_host(authority)
}

/// Whether a `Sec-Fetch-Site` header value names a cross-site request.
pub fn is_cross_site(value: &str) -> bool {
    value.trim().eq_ignore_ascii_case("cross-site")
}

/// The reason a request's `Host`, `Sec-Fetch-Site` or `Origin` header is
/// refused, in that order; none when all pass.
pub fn refused_headers(host_ok: bool, cross_site: bool, origin_ok: bool) -> Option<&'static str> {
    if !host_ok {
        Some("Host header must be loopback")
    } else if cross_site {
        Some("cross-site requests are refused")
    } else if !origin_ok {
        Some("Origin header must be loopback")
    } else {
        None
    }
}

/// The media type part of a `Content-Type` header, before any `;` parameters.
fn media_type_of(content_type: &str) -> &str {
    match content_type.split_once(';') {
        Some((media, _)) => media.trim(),
        None => content_type.trim(),
    }
}

/// Whether `content_type` is `application/json` (parameters aside).
pub fn is_json(content_type: &str) -> bool {
    body_kind(content_type) == Some(BodyKind::Json)
}

/// What body media type a command request carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyKind {
    Json,
    Ndjson,
    Multipart,
}

/// Parses a command request's `Content-Type` into its [`BodyKind`]; none
/// for any other media type (such as `text/plain` or form-encoded bodies).
pub fn body_kind(content_type: &str) -> Option<BodyKind> {
    let media = media_type_of(content_type);
    if media.eq_ignore_ascii_case("application/json") {
        Some(BodyKind::Json)
    } else if media.eq_ignore_ascii_case("application/x-ndjson") {
        Some(BodyKind::Ndjson)
    } else if media.eq_ignore_ascii_case("multipart/form-data") {
        Some(BodyKind::Multipart)
    } else {
        None
    }
}

/// Whether the command at `path` accepts a body of `kind`: `/changes`
/// accepts NDJSON or JSON, `/add` and `/review` accept JSON or multipart,
/// and every other command accepts JSON alone.
pub fn command_accepts(path: &str, kind: BodyKind) -> bool {
    match path {
        "/changes" => matches!(kind, BodyKind::Ndjson | BodyKind::Json),
        "/add" | "/review" => matches!(kind, BodyKind::Json | BodyKind::Multipart),
        _ => kind == BodyKind::Json,
    }
}

/// Since when the latest of an image's `versions`, the first first, has no
/// verdict in a submitted review: when the first after the latest one judged
/// was made; none when it has one.
pub fn unjudged(versions: &[Version]) -> Option<i64> {
    // A loop, not an iterator chain: Flux cannot check `rev().take_while()`.
    let mut since: Option<i64> = None;
    for version in versions {
        since = match version.verdict {
            Some(_) => None,
            None => since.or(Some(version.created_at)),
        };
    }
    since
}

/// The path of the desk at project `id` on `serve`.
pub fn inbox_page(id: i64) -> String {
    format!("/?project={id}")
}

/// The path of the desk at batch `id` alone on `serve`.
pub fn batch_page(id: i64) -> String {
    format!("/?batch={id}")
}

/// The directory of an image's `path` from its repo's root: all before its
/// last `/`, empty at the root.
pub fn directory(path: &str) -> &str {
    match path.rsplit_once('/') {
        Some((directory, _)) => directory,
        None => "",
    }
}

/// A project: its id, and what it is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Project {
    pub id: i64,
    /// Its origin, normalized: `host/owner/repo`.
    pub project: String,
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

/// One step of a flow, its picture, and the states off the flow's main line
/// under it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct StepShown {
    #[serde(flatten)]
    pub step: crate::Step,
    #[serde(flatten)]
    pub picture: Picture,
    /// The states of its screen no step is that lie under it
    /// ([`Home::Under`](crate::card::Home)), by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<ScreenState>,
}

/// A step's picture, under `"picture"`: each that stands for it, the latest
/// of one deleted, or a gap.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(tag = "picture", rename_all = "snake_case")]
pub enum Picture {
    /// The pictures of the step's screen state.
    Rendered { rendered: ScreenState },
    /// Of a flow deleted, the picture of it the latest batch that rendered
    /// it drew, the one [`shown`].
    Latest { latest: Box<Latest> },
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

/// One screen, its states by name.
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

/// One directory, its images by path.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Directory {
    /// From the repo's root, empty at the root.
    pub directory: String,
    pub images: Vec<Shown>,
}

/// An image at the version shown, beside its baseline.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Shown {
    pub image: i64,
    pub path: String,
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
    /// What the commits say changed in it: what [`crate::described::since`]
    /// reads.
    #[serde(skip)]
    pub texts: Vec<crate::described::Said>,
}

/// A version beside its baseline.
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

/// A comment on a version, as the desk and a receipt show it.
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
    /// What the commits say changed since each before it, by its number
    /// (ADR 0029).
    pub changes: BTreeMap<i64, Vec<String>>,
    pub said: Vec<Remarked>,
}

/// What the person said of one version of a picture: a comment at its place,
/// or a `needs_change` with none, its text its review's summary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Remarked {
    /// The comment, as `done` takes it; none for a `needs_change`.
    pub id: Option<i64>,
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

/// A review as the desk lists it: its summary, and where it went.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewRow {
    pub id: i64,
    pub summary: String,
    /// When it was submitted, in seconds since the epoch.
    pub submitted_at: i64,
    pub delivery: Delivery,
}

/// A submitted review's receipt: all an agent reads of it, as the store
/// holds it, and the issue it was filed as or joined. Reading it marks nothing read.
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
    /// The comment it joined an earlier review's issue as; left out when it
    /// joined none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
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

/// A project in the inbox: its pictures to look at, the text items that
/// wait and since when, the reviews agents wait on, and where it is on the
/// desk.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Inboxed {
    #[serde(flatten)]
    pub project: Project,
    pub pending: Pendings,
    /// When the text item waiting longest was added, in seconds since the
    /// epoch; none when none waits.
    pub since: Option<i64>,
    pub awaited: Vec<Awaited>,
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

/// How much waits for a verdict.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Pendings {
    /// Text items no review judged yet (ADR 0013).
    pub text: u32,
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

/// What a card of the desk gathers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gathers {
    /// A flow: every step with its latest picture, and under each the
    /// states off its main line.
    Flow { flow: FlowShown },
    /// A screen in no flow: each of its states.
    Screen { screen: Screen },
    /// A directory of pictures no manifest named: each one.
    Directory { directory: Directory },
}

/// A text item as the desk shows it (ADR 0013): what it says, where it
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

/// The image version a text item is about: the image's id on the desk,
/// its path, the version's number, and the batch that made it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextImage {
    pub image: i64,
    pub path: String,
    /// What it is called ([`crate::card::title`]).
    pub title: String,
    pub seq: i64,
    pub batch: i64,
}
