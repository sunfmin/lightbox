//! The browse pages: each path's view read from the store
//! (`lightbox_service::browse`), answered as HTML, or as JSON under `/api`;
//! the blobs, whole or scaled down; and the page's own style and script, built into the binary.

use std::fmt::Write;

use agent_cli_runtime::{Refusal, Refused};
use lightbox_core::card::{file, within, words};
use lightbox_core::desk::{Desk, went};
use lightbox_core::language::DIMENSION;
use lightbox_core::thumbnail::{Width, widths};
use lightbox_core::view::{
    BatchPage, BatchRow, Batches, Clashed, Comment, Compared, Comparison, FlowShown, History,
    POSTS, Picture, Project, ProjectFlows, Projects, Receipt, ReviewRow, ScreenState, Shown,
    TextShown, Variant, Version, inbox_page,
};
use lightbox_core::{Change, Delivery, Geometry, Languages, Verdict};
use lightbox_service::inbox::{self, Asked};
use lightbox_service::{Process, browse, thumbnail};

mod desk;
mod http;
mod receipt;

/// Every page's style.
const STYLE: &str = include_str!("web/page.css");

/// Every page's script: times in the reader's zone, the comparison's
/// overlay of the pixels that differ, and the review being written.
const SCRIPT: &str = include_str!("web/page.js");

/// The desk's script (ADR 0021), after the page's, whose helpers it uses.
const DESK: &str = include_str!("web/desk.js");

/// Where the person is in each project, as their browser keeps it.
const PLACES: &str = include_str!("web/places.js");

/// What one path shows: as JSON, the view itself.
#[derive(serde::Serialize)]
#[serde(untagged)]
enum View {
    Desk(Desk),
    Projects(Projects),
    Batches(Batches),
    Flows(ProjectFlows),
    Batch(BatchPage),
    History(History),
    Comparison(Comparison),
    Receipt(Receipt),
}

/// An answer: its status, its content type and its body; a redirect's body
/// is the address it leads to.
type Answered = (u16, &'static str, Vec<u8>);

/// A variant's dimensions by name.
type Variants = std::collections::BTreeMap<String, String>;

/// Each project's short name, by its id ([`browse::names`]).
type Names = std::collections::BTreeMap<i64, String>;

/// Answers each request `client`, a browser's connection, sends, from
/// `process`'s store, on this thread.
pub fn converse(process: &Process, client: std::net::TcpStream) {
    http::converse(client, |method, url, body| {
        if method == "POST" && POSTS.contains(&url) {
            post(process, body)
        } else {
            answered(process, method, url)
        }
    });
}

/// The most bytes a submitted review's `Request` may be.
const REVIEW_LIMIT: u64 = 1024 * 1024;

/// What the page posts to one of [`POSTS`]: the body, that command's `Request`, answered by the one `handle` with its
/// `Answer`, as the command's path answers it.
fn post(process: &Process, body: &mut dyn std::io::Read) -> Answered {
    use agent_cli_runtime::Outcome;
    let mut bytes = Vec::new();
    let mut limited = std::io::Read::take(body, REVIEW_LIMIT + 1);
    if std::io::Read::read_to_end(&mut limited, &mut bytes).is_err() {
        return text(400, "the review could not be read");
    }
    if bytes.len() as u64 > REVIEW_LIMIT {
        return text(413, "a review is at most 1 MiB");
    }
    use lightbox_core::Request::{self, Deliver, Submit};
    let answer = match serde_json::from_slice(&bytes) {
        Ok(
            request @ (Submit { .. }
            | Deliver { .. }
            | Request::Languages { .. }
            | Request::Display { .. }
            | Request::Look { .. }),
        ) => lightbox_service::answer(process, request),
        Ok(_) => lightbox_core::Answer::usage(String::from(
            "only `submit`, `deliver`, `languages`, `display` and `look` are answered here",
        )),
        Err(error) => {
            lightbox_core::Answer::usage(format!("the body is not a page's Request: {error}"))
        }
    };
    let body = serde_json::to_vec(&answer).unwrap_or_default();
    (answer.http_status(), "application/json", body)
}

/// What `method url` answers.
fn answered(process: &Process, method: &str, url: &str) -> Answered {
    if !matches!(method, "GET" | "HEAD") {
        return text(405, "a page is only read: GET it");
    }
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    match path {
        "/page.css" => return (200, "text/css; charset=utf-8", STYLE.into()),
        "/page.js" => return (200, "text/javascript; charset=utf-8", SCRIPT.into()),
        "/desk.js" => return (200, "text/javascript; charset=utf-8", DESK.into()),
        "/places.js" => return (200, "text/javascript; charset=utf-8", PLACES.into()),
        // Only the browser knows the project last open in it.
        "/" if !query.contains("project=") && !query.contains("batch=") => {
            return (200, "text/html; charset=utf-8", desk::ENTER.into());
        }
        "/api/version" => {
            let version = serde_json::json!({ "version": lightbox_core::VERSION });
            return (200, "application/json", version.to_string().into_bytes());
        }
        _ => {}
    }
    if let Some(sha256) = path.strip_prefix("/blobs/") {
        return picture(browse::blob(process, sha256));
    }
    if let Some((sha256, width)) = path
        .strip_prefix("/thumbnails/")
        .and_then(|asked| asked.split_once('/'))
    {
        return match Width::asked(width) {
            Some(width) => picture(thumbnail::thumbnail(process, sha256, width)),
            None => text(
                400,
                &format!("a thumbnail's width is one of {}", widths(", ")),
            ),
        };
    }
    let (api, path) = match path.strip_prefix("/api") {
        Some(path) => (true, path),
        None => (false, path),
    };
    // Where each project's inbox was before the desk: kept in others' notes.
    if let ["", "projects", project, "inbox"] = path.split('/').collect::<Vec<_>>()[..]
        && let Ok(project) = project.parse()
    {
        let under = if api { "/api" } else { "" };
        return text(302, &format!("{under}{}", inbox_page(project)));
    }
    if api {
        match opened(process, path) {
            Ok(Some(json)) => return (200, "application/json", json.to_string().into_bytes()),
            Ok(None) => {}
            Err(refusal) => return refused(refusal),
        }
    }
    match read(process, path, query) {
        Ok(Some(view)) if api => (
            200,
            "application/json",
            serde_json::to_vec(&view).unwrap_or_default(),
        ),
        Ok(Some(view)) => match browse::names(process) {
            Ok(names) => {
                let html = html(&view, &names).into_bytes();
                (200, "text/html; charset=utf-8", html)
            }
            Err(refusal) => refused(refusal),
        },
        Ok(None) => text(404, "nothing is at this path"),
        Err(refusal) => refused(refusal),
    }
}

/// What the desk reads once a thing on it is opened, JSON alone: what lies
/// behind a picture, what is deleted of a project, its text items judged;
/// none for any other path.
fn opened(process: &Process, path: &str) -> Result<Option<serde_json::Value>, Refusal> {
    let parts: Vec<&str> = path.split('/').skip(1).collect();
    Ok(match parts.as_slice() {
        ["images", image, "versions", seq, "past"] => match (image.parse(), seq.parse()) {
            (Ok(image), Ok(seq)) => {
                browse::past(process, image, seq)?.map(|past| serde_json::json!(past))
            }
            _ => None,
        },
        ["projects", project, "deleted"] => match project.parse() {
            Ok(project) => browse::deleted::page(process, project)?
                .map(|deleted| serde_json::json!({ "cards": went(&deleted) })),
            Err(_) => None,
        },
        ["projects", project, "judged"] => match project.parse() {
            Ok(project) => {
                let texts = lightbox_service::text::read(process, project)?;
                Some(serde_json::json!({ "texts": texts }))
            }
            Err(_) => None,
        },
        _ => None,
    })
}

/// A version's picture, as its bytes say what it is; none, no version's.
fn picture(read: Result<Option<Vec<u8>>, Refusal>) -> Answered {
    match read {
        Ok(Some(bytes)) => {
            let media = lightbox_core::media_type(&bytes);
            (200, media.unwrap_or("application/octet-stream"), bytes)
        }
        Ok(None) => text(404, "no version is this blob"),
        Err(refusal) => refused(refusal),
    }
}

/// The branch a project's flows page follows with no `?branch=`: the
/// lineage factorium proves each change on.
const LINEAGE: &str = "proving";

/// The view at `path`, with the query `query`; none when nothing is there.
fn read(process: &Process, path: &str, query: &str) -> Result<Option<View>, Refusal> {
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    let id = |part: &str| part.parse::<i64>().ok();
    let all = query.split('&').any(|pair| pair == "all=1");
    let asked = |name: &str| {
        let mut pairs = query.split('&').filter_map(|pair| pair.split_once('='));
        pairs.find_map(|(asked, value)| (asked == name).then(|| unescaped(value)))
    };
    let branch = asked("branch").unwrap_or_else(|| LINEAGE.to_owned());
    let opened = match asked("batch") {
        Some(batch) => match id(&batch) {
            Some(id) => Asked::Batch { id, all },
            None => return Ok(None),
        },
        None => Asked::Project(asked("project").and_then(|project| id(&project))),
    };
    Ok(match parts.as_slice() {
        [""] => inbox::desk(process, opened)?.map(View::Desk),
        ["projects"] => Some(View::Projects(browse::projects(process)?)),
        ["projects", project] => match id(project) {
            Some(project) => browse::batches(process, project)?.map(View::Batches),
            None => None,
        },
        ["projects", project, "flows"] => match id(project) {
            Some(project) => browse::flows(process, project, &branch)?.map(View::Flows),
            None => None,
        },
        ["batches", batch] => match id(batch) {
            Some(batch) => browse::batch(process, batch, all)?.map(View::Batch),
            None => None,
        },
        ["reviews", review] => match id(review) {
            Some(review) => lightbox_service::receipt::receipt(process, review)?.map(View::Receipt),
            None => None,
        },
        ["images", image] => match id(image) {
            Some(image) => browse::history(process, image)?.map(View::History),
            None => None,
        },
        ["images", image, "versions", seq] => match (id(image), id(seq)) {
            (Some(image), Some(seq)) => {
                browse::comparison(process, image, seq)?.map(View::Comparison)
            }
            _ => None,
        },
        _ => None,
    })
}

/// A plain answer of `status`.
fn text(status: u16, message: &str) -> Answered {
    (status, "text/plain; charset=utf-8", message.into())
}

/// The store's refusal, as the runtime writes one.
fn refused(refusal: Refusal) -> Answered {
    let refused = Refused::from(refusal);
    let body = serde_json::to_vec(&refused).unwrap_or_default();
    (500, "application/json", body)
}

/// `view` as a page, each project called as `names` says.
fn html(view: &View, names: &Names) -> String {
    let mut body = String::new();
    let title = match view {
        View::Desk(view) => desk::page(&mut body, view),
        View::Projects(view) => projects(&mut body, view, names),
        View::Batches(view) => batches(&mut body, view, names),
        View::Flows(view) => project_flows(&mut body, view, names),
        View::Batch(view) => batch(&mut body, view, names),
        View::History(view) => history(&mut body, view, names),
        View::Comparison(view) => comparison(&mut body, view, names),
        View::Receipt(view) => receipt::page(&mut body, view),
    };
    let (class, dialog, desk) = match view {
        View::Desk(_) => (
            " class=desking",
            receipt::DIALOG,
            "<script src=/places.js></script><script src=/desk.js></script>",
        ),
        View::Batch(_) | View::Comparison(_) => ("", receipt::DIALOG, ""),
        _ => ("", "", ""),
    };
    format!(
        "<!doctype html><html lang=en data-thumbnails=\"{widths}\"><head><meta charset=utf-8>\
         <meta name=viewport content=\"width=device-width, initial-scale=1\">\
         <title>{title} · lightbox</title><link rel=stylesheet href=/page.css></head>\
         <body{class}><main>{body}</main>{dialog}<script src=/page.js></script>{desk}</body></html>",
        title = escape(&title),
        widths = widths(" "),
    )
}

/// What every page's bar begins with, the desk's too.
const HOME: &str = "<b>lightbox</b> · <a href=/projects>every project</a>";

/// The bar over every page but the desk: the way back there, which the
/// script leads to the card one came from, then where the page is.
fn bar(out: &mut String, project: Option<&Project>, names: &Names) {
    let _ = write!(
        out,
        "<nav class=bar><a class=back href=/>Back to the desk</a><span>{HOME}"
    );
    if let Some(project) = project {
        let _ = write!(
            out,
            " · <a href=/projects/{id} title=\"{origin}\">{name}</a>",
            id = project.id,
            origin = escape(&project.project),
            name = escape(called(project, names)),
        );
    }
    out.push_str("</span></nav>");
}

/// `project`'s short name, its origin while it has none.
fn called<'a>(project: &'a Project, names: &'a Names) -> &'a str {
    names.get(&project.id).unwrap_or(&project.project)
}

/// The button that starts a review of batch `batch` of `project` with its
/// summary alone; where it is, the script draws the review column, once
/// there is something to send, and takes comments, and verdicts in a batch
/// of `awaited`, those whose review an agent waits on.
fn summarize(project: &Project, names: &Names, batch: i64, awaited: &[i64]) -> String {
    format!(
        "<button type=button class=summarize data-project={id} data-name=\"{name}\" data-batch={batch} data-awaited=\"{awaited:?}\">Write a summary</button>",
        id = project.id,
        name = escape(called(project, names)),
    )
}

/// Where the script lists, by project, the comments this browser keeps
/// and has not sent yet, each linked to where they are submitted.
const UNSENT: &str = "<div id=unsent></div>";

/// Every project on the machine: its title.
fn projects(out: &mut String, view: &Projects, names: &Names) -> String {
    bar(out, None, names);
    out.push_str("<h1>Projects</h1>");
    out.push_str(UNSENT);
    if view.projects.is_empty() {
        out.push_str(
            "<p class=quiet>No pictures yet: <code>lightbox add &lt;dir&gt;</code>, run in a repo, records a render's.</p>",
        );
        return String::from("Projects");
    }
    out.push_str(
        "<div class=rows><table><tr><th>Project<th class=count>Images<th class=count>Batches<th>Latest batch</tr>",
    );
    for row in &view.projects {
        let _ = write!(
            out,
            "<tr><td><a href=/projects/{id}>{name}</a> <span class=origin>{origin}</span><td class=count>{images}<td class=count>{batches}<td>{latest}</tr>",
            id = row.project.id,
            name = escape(called(&row.project, names)),
            origin = escape(&row.project.project),
            images = row.images,
            batches = row.batches,
            latest = row.latest.map(time).unwrap_or_default(),
        );
    }
    out.push_str("</table></div>");
    String::from("Projects")
}

/// A project's batches: its title.
fn batches(out: &mut String, view: &Batches, names: &Names) -> String {
    bar(out, Some(&view.project), names);
    let title = called(&view.project, names);
    let _ = write!(
        out,
        "<h1>{name}</h1><p class=origin>{origin}</p>\
         <p><a href=\"{inbox}\">On the desk</a> · <a href=/projects/{id}/flows>Its flows</a></p>",
        name = escape(title),
        origin = escape(&view.project.project),
        id = view.project.id,
        inbox = inbox_page(view.project.id),
    );
    out.push_str(
        "<div class=rows><table><tr><th>Batch<th>Submitted<th>Branch<th>By<th>What it did</tr>",
    );
    for row in &view.batches {
        let _ = write!(
            out,
            "<tr><td><a href=/batches/{id}>#{id}</a><td>{time}<td>{branch}<td>{by}<td>{counts}</tr>",
            id = row.id,
            time = time(row.created_at),
            branch = escape(row.branch.as_deref().unwrap_or("(detached)")),
            by = escape(&row.submitter),
            counts = counts(row),
        );
    }
    out.push_str("</table></div>");
    if !view.texts.is_empty() {
        out.push_str("<h2>Text items</h2>");
        for text in &view.texts {
            text_item(out, text);
        }
    }
    title.to_owned()
}

/// A text item (ADR 0013): its title, where it came from, the version it is
/// about, its body as written, and its verdict.
fn text_item(out: &mut String, text: &TextShown) {
    let about = match &text.image {
        Some(image) => format!(
            ", about <a href=/images/{id}/versions/{seq} title=\"{path}\">{title} v{seq}</a>",
            id = image.image,
            seq = image.seq,
            path = escape(&image.path),
            title = escape(&image.title),
        ),
        None => String::new(),
    };
    let commit = text.commit.as_deref().unwrap_or_default();
    let commit = commit.get(..7).unwrap_or(commit);
    let _ = write!(
        out,
        "<article class=text-item><h3>{title}</h3>\
         <p class=quiet>By {by} on {branch} {commit}, {when}{about}</p>\
         <div class=text-body>{body}</div>",
        title = escape(&text.title),
        by = escape(&text.submitter),
        branch = escape(text.branch.as_deref().unwrap_or("(detached)")),
        commit = escape(commit),
        when = time(text.created_at),
        body = escape(&text.body),
    );
    if let Some(verdict) = text.verdict {
        let note = text.note.as_deref().unwrap_or_default();
        let _ = write!(
            out,
            "<p>{badge} {note}</p>",
            badge = badge(verdict.as_str()),
            note = escape(note),
        );
    } else {
        out.push_str("<p><span class=\"badge new\">Waiting</span></p>");
    }
    out.push_str("</article>");
}

/// The languages the page shows, closed until pressed: those to choose
/// from, for the script to post; nothing when there is none.
fn picker(out: &mut String, languages: &Languages) {
    if languages.is_empty() {
        return;
    }
    let shown = match languages.chosen.as_slice() {
        [] => String::from("all"),
        chosen => escape(&chosen.join(", ")),
    };
    let _ = write!(
        out,
        "<details class=languages><summary>Languages: {shown}</summary><form>\
         <p class=quiet>In every project. None ticked shows all.</p><p>"
    );
    for language in &languages.offered {
        let checked = if languages.chosen.contains(language) {
            " checked"
        } else {
            ""
        };
        let _ = write!(
            out,
            "<label><input type=checkbox name=language value=\"{language}\"{checked}> {language}</label> ",
            language = escape(language),
        );
    }
    out.push_str("</p><p><button>Show these</button> <output></output></p></form></details>");
}

/// The languages of the pictures folded, rendered in `variants`, as their
/// button names them: "2 other languages: ar, de".
fn others<'a>(variants: impl Iterator<Item = &'a Variants>) -> String {
    let languages: std::collections::BTreeSet<&str> = variants
        .filter_map(|variant| variant.get(DIMENSION))
        .map(String::as_str)
        .collect();
    let names: Vec<&str> = languages.into_iter().collect();
    format!(
        "{count}: {names}",
        count = plural(names.len(), "other language"),
        names = escape(&names.join(", ")),
    )
}

/// A project's flows, each step with its latest picture on the branch
/// the page follows: its title.
fn project_flows(out: &mut String, view: &ProjectFlows, names: &Names) -> String {
    bar(out, Some(&view.project), names);
    let _ = write!(
        out,
        "<h1>Flows</h1><p class=quiet>On <code>{branch}</code>",
        branch = escape(&view.branch),
    );
    match view.batch {
        Some(batch) => {
            let _ = write!(
                out,
                ", as <a href=/batches/{batch}>batch #{batch}</a> declared them</p>"
            );
        }
        None => out.push_str(", where no batch declared any</p>"),
    }
    picker(out, &view.languages);
    for shown in &view.flows {
        flow(out, shown, view.batch.unwrap_or_default());
    }
    format!("{}'s flows", called(&view.project, names))
}

/// One flow: its name and description, then its strip, its steps in order,
/// each numbered, with its picture; one `batch` rendered says when it is
/// new or changed, and takes a verdict in its review. Rows level
/// across the steps: above each picture its number, name, and new or
/// changed; the picture; under it its description and its variants.
fn flow(out: &mut String, flow: &FlowShown, batch: i64) {
    let _ = write!(
        out,
        "<h2>{name}</h2><p class=quiet>{description}</p>",
        name = escape(&flow.name),
        description = escape(&flow.description),
    );
    let commons: Vec<&Variants> = flow.variant.iter().chain(&flow.beside).collect();
    out.push_str("<ol class=strip>");
    for (at, step) in flow.steps.iter().enumerate() {
        let together = match &step.picture {
            Picture::Rendered { rendered } => 1 + rendered.beside.len(),
            Picture::Latest { latest } => 1 + latest.beside.len(),
            Picture::Gap => 1,
        };
        let (gap, outcome) = match &step.picture {
            Picture::Rendered { rendered } if rendered.outcome != Change::Unchanged => {
                let badge = badge(rendered.outcome.as_str());
                let amount = amount(representative(rendered));
                ("", format!(" {badge}{amount}"))
            }
            Picture::Gap => (" gap", String::new()),
            _ => ("", String::new()),
        };
        let _ = write!(
            out,
            "<li class=\"step{gap}\" style=\"--together:{together}\"><p><b class=number>{number}</b> <b>{name}</b>{outcome}</p>",
            number = at + 1,
            name = escape(&step.step.name),
        );
        let description = format!("{}<br>", escape(&step.step.description));
        match &step.picture {
            Picture::Rendered { rendered } => {
                let title = within(&flow.name, &step.step.name);
                screen_state(out, rendered, batch, &title, &commons, Some(&description));
            }
            Picture::Latest { latest } => {
                for (at, variant) in std::iter::once(&latest.variant)
                    .chain(&latest.beside)
                    .enumerate()
                {
                    let caption = if at == 0 { description.as_str() } else { "" };
                    earlier(out, variant, latest.batch, &commons, caption);
                }
            }
            Picture::Gap => {
                let _ = write!(
                    out,
                    "<figure><figcaption>{description}No picture of this step yet</figcaption></figure>",
                );
            }
        }
        out.push_str("</li>");
    }
    out.push_str("</ol>");
}

/// The picture shown for `state` beside its baseline, when the batch
/// changed it.
fn representative(state: &ScreenState) -> Option<&Compared> {
    let variant = state.variants.get(state.representative)?;
    changed(variant.shown.outcome, &variant.shown.compared)
}

/// A picture in `shown`, a variant none of its flow's `commons`: a badge
/// naming it, to open its caption; empty when it is the flow's, or no
/// flow's.
fn other(shown: &Variants, commons: &[&Variants]) -> String {
    if commons.is_empty() || commons.contains(&shown) {
        return String::new();
    }
    let names: Vec<String> = commons.iter().map(|common| values(common)).collect();
    format!(
        "<span class=\"badge other\" title=\"not the flow's variant, {common}\">{shown}</span> ",
        common = escape(&names.join(" or ")),
        shown = escape(&values(shown)),
    )
}

/// A picture batch `batch` rendered, shown on another batch's page or on
/// the flows page, labelled when in none of its flow's `commons`;
/// `caption`, HTML, first under it.
fn earlier(out: &mut String, variant: &Variant, batch: i64, commons: &[&Variants], caption: &str) {
    let shown = &variant.shown;
    let version = &shown.compared.version;
    let label = other(&variant.variant, commons);
    let _ = write!(
        out,
        "<figure><a href=/images/{image}/versions/{seq}><img loading=lazy {src} alt=\"\"></a>\
         <figcaption>{caption}{label}<span class=quiet>v{seq}, from <a href=/batches/{batch}>batch #{batch}</a></span></figcaption></figure>",
        image = shown.image,
        seq = version.seq,
        src = scaled_down(version, STRIP),
    );
}

/// `text` from a query, its `+` and `%XX` decoded.
fn unescaped(text: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = text.as_bytes();
    while let Some((&byte, after)) = rest.split_first() {
        let hex = after.get(..2).and_then(|hex| std::str::from_utf8(hex).ok());
        match (byte, hex.and_then(|hex| u8::from_str_radix(hex, 16).ok())) {
            (b'%', Some(decoded)) => {
                bytes.push(decoded);
                rest = after.get(2..).unwrap_or_default();
            }
            (b'+', _) => {
                bytes.push(b' ');
                rest = after;
            }
            _ => {
                bytes.push(byte);
                rest = after;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// A batch's images by directory: its title.
fn batch(out: &mut String, view: &BatchPage, names: &Names) -> String {
    let row = &view.batch;
    let title = format!("Batch #{}", row.id);
    bar(out, Some(&view.project), names);
    let _ = write!(
        out,
        "<header class=head><div class=words><h1>{title}</h1><p>{counts}</p>\
         <p class=quiet>{time}, by {by}, on <code>{branch}</code> at <code>{commit}</code>, from <code>{worktree}</code></p></div>\
         <div class=acts>{summarize}</div></header>",
        counts = counts(row),
        time = time(row.created_at),
        by = escape(&row.submitter),
        branch = escape(row.branch.as_deref().unwrap_or("(detached)")),
        commit = escape(
            &row.commit
                .as_deref()
                .unwrap_or("")
                .chars()
                .take(10)
                .collect::<String>()
        ),
        worktree = escape(&row.worktree),
        summarize = summarize(&view.project, names, row.id, &view.awaited),
    );
    picker(out, &view.languages);
    clashes(out, &view.clashes, row.id);
    for shown in &view.flows {
        flow(out, shown, row.id);
    }
    for screen in &view.screens {
        let name = words(&screen.screen);
        let _ = write!(out, "<h2>{}</h2><div class=grid>", escape(&name));
        for state in &screen.states {
            let title = within(&name, &words(&state.state));
            screen_state(out, state, row.id, &title, &[], None);
        }
        out.push_str("</div>");
    }
    for directory in &view.directories {
        let name = match directory.directory.as_str() {
            "" => "(the repo's root)",
            name => name,
        };
        let _ = write!(out, "<h2>{}</h2><div class=grid>", escape(name));
        for shown in &directory.images {
            let name = file(&shown.path);
            card(out, shown, row.id, (name, name), "");
        }
        out.push_str("</div>");
    }
    match (view.all, view.folded) {
        (true, _) => {
            out.push_str("<p class=quiet><a href=?>Only the new and changed</a></p>");
        }
        (false, 0) => {}
        (false, folded) => {
            let _ = write!(
                out,
                "<p class=quiet>{folded} unchanged, folded away: <a href=?all=1>show them</a></p>"
            );
        }
    }
    submitted(out, "Reviews submitted", &view.reviews);
    title
}

/// The reviews submitted, under `heading`, each with where it went: the issue it was
/// delivered as, or why it was not, and its receipt to open. The section
/// is there with none too: the script reads it anew once one is submitted.
fn submitted(out: &mut String, heading: &str, reviews: &[ReviewRow]) {
    out.push_str("<section id=reviews>");
    if !reviews.is_empty() {
        let _ = write!(out, "<h2>{heading}</h2><ol class=reviews>");
    }
    for review in reviews {
        let went = match &review.delivery {
            Delivery::Pending | Delivery::NothingToActOn => String::new(),
            Delivery::Delivered { issue: Some(issue) } => format!("as the issue {}", escape(issue)),
            Delivery::Delivered { issue: None } => {
                String::from("to the <code>lightbox review</code> that waited for it")
            }
            Delivery::Undelivered { reason } => {
                format!("{} {}", escape(reason), deliver_again(review.id))
            }
        };
        let _ = write!(
            out,
            "<li>{badge} {went} \
             <span class=quiet>review #{id}, {time}</span> \
             <a href=/reviews/{id}>What you submitted</a><br>{summary}</li>",
            badge = badge(review.delivery.parts().0),
            id = review.id,
            time = time(review.submitted_at),
            summary = escape(&review.summary),
        );
    }
    if !reviews.is_empty() {
        out.push_str("</ol>");
    }
    out.push_str("</section>");
}

/// The button that delivers review `review`, undelivered, again, and where
/// the script says how that went.
fn deliver_again(review: i64) -> String {
    format!(
        "<button type=button class=deliver data-review={review}>Deliver again</button> \
         <output class=delivering></output>"
    )
}

/// What every page calls `word`, an outcome, a verdict or a state as the
/// store writes it, in its hue: "Changed", "Needs change".
fn badge(word: &str) -> String {
    format!("<span class=\"badge {word}\">{}</span>", words(word))
}

/// The verdict of `version` of image `image`, at `path`, called `title`,
/// judged in batch `batch`: its verdict in the latest review that judged
/// it; where the script adds the buttons that give it one, in a batch whose
/// review an agent waits on.
fn choice(image: i64, path: &str, title: &str, version: &Version, batch: i64) -> String {
    let given = match version.verdict {
        Some(_) => format!(
            "<span class=quiet>Judged</span> {}",
            verdict(version.verdict)
        ),
        None => String::new(),
    };
    format!(
        "<span class=verdicts {about}>{given}</span>",
        about = about(image, path, title, version, batch),
    )
}

/// What the draft keeps of a version judged or commented on, as an
/// element's attributes: which version, of which image at which path,
/// called `title`, its picture and size, for the review's record of it, and
/// the batch it is judged in, which its review is of.
fn about(image: i64, path: &str, title: &str, version: &Version, batch: i64) -> String {
    format!(
        "data-image={image} data-version={seq} data-path=\"{path}\" data-title=\"{title}\" \
         data-sha256={sha} data-width={width} data-height={height} data-batch={batch}",
        seq = version.seq,
        path = escape(path),
        title = escape(title),
        sha = version.sha256,
        width = version.width,
        height = version.height,
    )
}

/// A verdict a review gave, as a badge, "Passed" as the desk says it;
/// nothing for none.
fn verdict(verdict: Option<Verdict>) -> String {
    match verdict {
        Some(Verdict::Pass) => String::from("<span class=\"badge pass\">Passed</span> "),
        Some(verdict) => format!("{} ", badge(verdict.as_str())),
        None => String::new(),
    }
}

/// One image of batch `batch`: its thumbnail, linked to its comparison in
/// the batch's review, its name in the caption and its title in the review,
/// and its verdict there; `note`, HTML, before the verdict.
fn card(out: &mut String, shown: &Shown, batch: i64, (name, title): (&str, &str), note: &str) {
    let version = &shown.compared.version;
    let changed = changed(shown.outcome, &shown.compared);
    let _ = write!(
        out,
        "<figure><a href=/images/{image}/versions/{seq}?batch={batch}>{img}</a>\
         <figcaption>{badge}{amount} <b>{name}</b><br><span class=path>{path}</span><br>\
         <span class=quiet>v{seq}, {size}, <a href=/images/{image}>every version</a></span><br>{note}{choice}</figcaption></figure>",
        image = shown.image,
        seq = version.seq,
        img = thumbnail(version, GRID, changed),
        badge = badge(shown.outcome.as_str()),
        amount = amount(changed),
        name = escape(name),
        path = escape(&shown.path),
        size = size(version),
        choice = choice(shown.image, &shown.path, title, version, batch),
    );
}

/// The pictures of batch `batch` that were a clash, first and apart from
/// the others: each a card, captioned with its variant set and that of
/// the version it was measured against.
fn clashes(out: &mut String, clashes: &[Clashed], batch: i64) {
    if clashes.is_empty() {
        return;
    }
    out.push_str(
        "<h2>Clashes</h2><p class=quiet>Two pictures at one path: give each variant set a path of its own.</p>\
         <div class=grid>",
    );
    for clashed in clashes {
        let sets = format!(
            "<span class=quiet>Rendered {variants}, measured against {against}</span><br>",
            variants = escape(&values(&clashed.clash.variants)),
            against = escape(&values(&clashed.clash.against)),
        );
        let name = file(&clashed.shown.path);
        card(out, &clashed.shown, batch, (name, name), &sets);
    }
    out.push_str("</div>");
}

/// One state of a screen, its pictures called `title`: its representative
/// picture, captioned with the state, and every variant in a matrix that opens on a click, each with
/// what the batch did to it and its verdict, those folded behind a button
/// of their own; then the picture in each further language the person
/// chose. Each is labelled when a flow's step in none of its `commons`.
/// In a strip (`strip`, HTML, its description) the state and what the
/// batch did are above it, not in its caption.
fn screen_state(
    out: &mut String,
    state: &ScreenState,
    batch: i64,
    title: &str,
    commons: &[&Variants],
    strip: Option<&str>,
) {
    let shown = std::iter::once(&state.representative).chain(&state.beside);
    for (place, variant) in shown.filter_map(|at| state.variants.get(*at)).enumerate() {
        let version = &variant.shown.compared.version;
        // The first stands for the state, the others each for itself.
        let outcome = match place {
            0 => state.outcome,
            _ => variant.shown.outcome,
        };
        let changed = changed(variant.shown.outcome, &variant.shown.compared);
        let named = match (strip, place) {
            (Some(description), 0) => description.to_owned(),
            (Some(_), _) => String::new(),
            (None, _) => format!(
                "{badge}{amount} <b>{state}</b><br>",
                badge = badge(outcome.as_str()),
                amount = amount(changed),
                state = escape(&words(&state.state)),
            ),
        };
        let fitted = if strip.is_some() { STRIP } else { GRID };
        let _ = write!(
            out,
            "<figure><a href=/images/{image}/versions/{seq}?batch={batch}>{img}</a>\
             <figcaption>{named}{label}<span class=quiet>{values}</span>",
            image = variant.shown.image,
            seq = version.seq,
            img = thumbnail(version, fitted, changed),
            label = other(&variant.variant, commons),
            values = escape(&values(&variant.variant)),
        );
        if place == 0 {
            every_variant(out, state, batch, title);
        }
        out.push_str("</figcaption></figure>");
    }
}

/// Every variant of `state`, closed until pressed: those in the languages
/// shown in a matrix, those folded as cards behind a button.
fn every_variant(out: &mut String, state: &ScreenState, batch: i64, title: &str) {
    let (folded, open): (Vec<_>, Vec<_>) =
        (state.variants.iter().enumerate()).partition(|(at, _)| state.folded.contains(at));
    let open: Vec<&Variant> = open.into_iter().map(|(_, variant)| variant).collect();
    if !open.is_empty() {
        matrix(out, &open, batch, title);
    }
    if !folded.is_empty() {
        let _ = write!(
            out,
            "<details class=others><summary>{}</summary><div class=grid>",
            others(folded.iter().map(|(_, variant)| &variant.variant)),
        );
        for (_, variant) in folded {
            let name = values(&variant.variant);
            card(out, &variant.shown, batch, (&name, title), "");
        }
        out.push_str("</div></details>");
    }
}

/// `variants` of one state in a table that opens on a click: each one's
/// dimensions, what batch `batch` did to it, and its verdict.
fn matrix(out: &mut String, variants: &[&Variant], batch: i64, title: &str) {
    let _ = write!(
        out,
        "<details><summary>{}</summary><table><tr>",
        plural(variants.len(), "variant")
    );
    let dimensions: std::collections::BTreeSet<&String> = variants
        .iter()
        .flat_map(|variant| variant.variant.keys())
        .collect();
    for dimension in &dimensions {
        let _ = write!(out, "<th>{}", escape(dimension));
    }
    out.push_str("<th><th>Version<th>Verdict</tr>");
    for variant in variants {
        out.push_str("<tr>");
        for dimension in &dimensions {
            let value = variant.variant.get(*dimension).map_or("", String::as_str);
            let _ = write!(out, "<td>{}", escape(value));
        }
        let shown = &variant.shown;
        let version = &shown.compared.version;
        let _ = write!(
            out,
            "<td>{badge}<td><a href=/images/{image}/versions/{seq}?batch={batch} title=\"{path}\">v{seq}</a><td>{choice}</tr>",
            badge = badge(shown.outcome.as_str()),
            image = shown.image,
            seq = version.seq,
            path = escape(&shown.path),
            choice = choice(shown.image, &shown.path, title, version, batch),
        );
    }
    out.push_str("</table></details>");
}

/// A variant's values, in its dimensions' order, as a caption names them.
fn values(variant: &Variants) -> String {
    let values: Vec<&str> = variant.values().map(String::as_str).collect();
    values.join(", ")
}

/// An image's history: its title.
fn history(out: &mut String, view: &History, names: &Names) -> String {
    bar(out, Some(&view.project), names);
    let _ = write!(
        out,
        "<h1>{title}</h1><p class=path>{path}</p><div class=grid>",
        title = escape(&view.title),
        path = escape(&view.path),
    );
    for compared in &view.versions {
        let Compared {
            version, baseline, ..
        } = compared;
        let against = match baseline {
            Some(baseline) => format!(
                "against v{}{}",
                baseline.seq,
                how_much(Some(compared)).map_or_else(String::new, |said| format!(", {said}"))
            ),
            None => String::from("the first version"),
        };
        let _ = write!(
            out,
            "<figure><a href=/images/{image}/versions/{seq}>{img}</a>\
             <figcaption><b>v{seq}</b> <span class=quiet>from <a href=/batches/{batch}>batch #{batch}</a>, {against}</span><br>\
             <span class=quiet>{time}</span></figcaption></figure>",
            image = view.image,
            seq = version.seq,
            img = thumbnail(version, GRID, Some(compared)),
            time = time(version.created_at),
            batch = version.batch,
        );
    }
    out.push_str("</div>");
    view.title.clone()
}

/// A version beside its baseline, side by side and overlaid, its comments
/// and the review being written of it: its title.
fn comparison(out: &mut String, view: &Comparison, names: &Names) -> String {
    let version = &view.compared.version;
    bar(out, Some(&view.project), names);
    // Its scale: each picture fitted to its column's width (the page
    // scrolls down for a tall one), or at its actual size, a picture its
    // manifest scaled at its pixels over its scale.
    let _ = write!(
        out,
        "<header class=head><div class=words><h1>{title}</h1><p class=path>{path}</p>\
         <p>{badge}{amount} <span class=quiet>· v{seq} from <a href=/batches/{batch}>batch #{batch}</a>, \
         <a href=/images/{image}>every version</a></span></p></div>\
         <div class=acts><button type=button class=zoom aria-pressed=false>Actual size</button>{summarize}{choice}</div></header>",
        title = escape(&view.title),
        path = escape(&view.path),
        badge = badge(view.outcome.as_str()),
        amount = amount(changed(view.outcome, &view.compared)),
        seq = version.seq,
        batch = version.batch,
        image = view.image,
        summarize = summarize(&view.project, names, version.batch, &view.awaited),
        choice = choice(view.image, &view.path, &view.title, version, version.batch),
    );
    pair(out, view);
    if !view.comments.is_empty() {
        out.push_str("<h2>Comments</h2><ol class=comments>");
        for comment in &view.comments {
            remark(out, comment);
        }
        out.push_str("</ol>");
    }
    submitted(out, "Reviews submitted", &view.reviews);
    format!("{} v{}", view.title, version.seq)
}

/// The version beside its baseline, side by side and overlaid with the
/// pixels that differ marked; the version is the one to comment on, marked
/// with the comments made on it, the baseline says why it is that one.
fn pair(out: &mut String, view: &Comparison) {
    let Compared {
        version, baseline, ..
    } = &view.compared;
    let caption = format!("This version, v{}", version.seq);
    let new = figure(version, &caption, COMMENTING, Some(view));
    match baseline {
        None => {
            let _ = write!(out, "<div class=\"pair alone\">{new}</div>");
        }
        Some(baseline) => {
            let why = match baseline.verdict {
                Some(Verdict::Pass) => "The latest you passed",
                _ => "The one before: you passed none",
            };
            let _ = write!(
                out,
                "<div class=pair>{old}{new}<figure><canvas class=diff data-base=/blobs/{base_sha} data-new=/blobs/{sha} data-scale={scale}></canvas>\
                 <figcaption><b>Overlaid</b><br><span class=quiet><output></output></span></figcaption></figure></div>",
                old = figure(baseline, &format!("Baseline, v{}", baseline.seq), why, None),
                base_sha = baseline.sha256,
                sha = version.sha256,
                scale = version.scale,
            );
        }
    }
}

/// How a comment is made on a version's image.
const COMMENTING: &str = "Drag across it to comment on a region, or click it for a point";

/// A comment's place on `version`'s image, numbered `number`, as a box
/// drawn over it in percents of its size.
fn mark(out: &mut String, geometry: Geometry, version: &Version, number: usize) {
    let percent = |part: u32, whole: u32| f64::from(part) * 100.0 / f64::from(whole.max(1));
    let (x, y, size) = geometry.parts();
    let mut style = format!(
        "left:{:.3}%;top:{:.3}%",
        percent(x, version.width),
        percent(y, version.height)
    );
    let shape = match size {
        None => "point",
        Some((width, height)) => {
            let _ = write!(
                style,
                ";width:{:.3}%;height:{:.3}%",
                percent(width, version.width),
                percent(height, version.height)
            );
            "region"
        }
    };
    let _ = write!(
        out,
        "<span class=\"mark {shape}\" style=\"{style}\">{number}</span>"
    );
}

/// One comment in the list: its version, where, its text, its state and
/// the agent's note.
fn remark(out: &mut String, comment: &Comment) {
    let place = match comment.geometry.parts() {
        (x, y, None) => format!("at ({x}, {y})"),
        (x, y, Some((width, height))) => format!("at ({x}, {y}), {width}×{height}"),
    };
    let _ = write!(
        out,
        "<li>{state} {text} \
         <span class=quiet>on v{seq} {place}, review #{review}</span>",
        state = badge(comment.state.as_str()),
        text = escape(&comment.text),
        seq = comment.version,
        review = comment.review,
    );
    if let Some(note) = &comment.note {
        let _ = write!(out, "<br><span class=note>Agent: {}</span>", escape(note));
    }
    out.push_str("</li>");
}

/// `version`'s image, captioned `caption` and, in quiet ink, `hint`; with
/// `reviewed`, the comparison it is the version of, it is the one to
/// comment on, in a review of the batch that made it, marked with the
/// comments on it and outlined where it differs.
fn figure(version: &Version, caption: &str, hint: &str, reviewed: Option<&Comparison>) -> String {
    let mut image = format!("<img loading=lazy {} alt=\"\">", source(version));
    if let Some(view) = reviewed {
        image = format!(
            "<div class=annotate {about}><img loading=lazy {src} alt=\"\" draggable=false>",
            about = about(view.image, &view.path, &view.title, version, version.batch),
            src = source(version),
        );
        for (number, comment) in view.comments.iter().enumerate() {
            if comment.version == version.seq {
                mark(&mut image, comment.geometry, version, number + 1);
            }
        }
        image.push_str(&outline(&view.compared));
        image.push_str("</div>");
    }
    format!(
        "<figure>{image}<figcaption><b>{caption}</b> <span class=quiet>{size}, {time}<br>{hint}</span></figcaption></figure>",
        caption = escape(caption),
        size = size(version),
        time = time(version.created_at),
    )
}

/// Where `version`'s picture is, as an `img`'s attributes: with its scale
/// past 1 a `srcset` of its one density alone, so it is drawn at its
/// width and height over its scale, as on the screen it was rendered for
/// (a `src` beside it would be taken as the picture at 1x).
fn source(version: &Version) -> String {
    let sha = &version.sha256;
    match version.scale {
        0 | 1 => format!("src=/blobs/{sha}"),
        scale => format!("srcset=\"/blobs/{sha} {scale}x\""),
    }
}

/// The widest box, in CSS pixels, page.css gives a thumbnail: in a grid, a
/// lone column just short of two (`--thumb`) and `--thumb-height`; in a
/// strip, `--step-wide` by 9:16.
const GRID: (u32, u32) = (416, 520);
const STRIP: (u32, u32) = (280, 498);

/// As [`source`], scaled down to what is sharp in `fitted`, the box it is
/// shown in, where that is less than the whole: drawn at the same size, by
/// its density.
fn scaled_down(version: &Version, fitted: (u32, u32)) -> String {
    let Some(width) = Width::enough((version.width, version.height), fitted) else {
        return source(version);
    };
    let pixels = width.pixels();
    let density = f64::from(pixels) * f64::from(version.scale.max(1)) / f64::from(version.width);
    format!(
        "srcset=\"/thumbnails/{sha}/{pixels} {density:.4}x\"",
        sha = version.sha256
    )
}

/// `compared`, when a picture `outcome` made it changed: what the pages
/// say of how much and where.
fn changed(outcome: Change, compared: &Compared) -> Option<&Compared> {
    (outcome == Change::Changed).then_some(compared)
}

/// How much `changed`'s version differs from its baseline, in quiet ink
/// after a space: "2.8% changed"; nothing while it is not known.
fn amount(changed: Option<&Compared>) -> String {
    how_much(changed).map_or_else(String::new, |said| {
        format!(" <span class=amount>{said}</span>")
    })
}

/// What the pages say of how much `changed`'s version differs from its
/// baseline, none while it is not known.
fn how_much(changed: Option<&Compared>) -> Option<String> {
    let compared = changed?;
    let version = &compared.version;
    Some(compared.difference?.said((version.width, version.height)))
}

/// `version`'s thumbnail in `fitted`, as [`scaled_down`], with the box
/// `changed`'s version differs in outlined over it.
fn thumbnail(version: &Version, fitted: (u32, u32), changed: Option<&Compared>) -> String {
    let img = format!(
        "<img loading=lazy {} alt=\"\">",
        scaled_down(version, fitted)
    );
    match changed.map(outline) {
        Some(drawn) if !drawn.is_empty() => format!("<span class=outlined>{img}{drawn}</span>"),
        _ => img,
    }
}

/// The box `compared`'s version differs from its baseline in, dashed in
/// the pencil, to lay over its picture: drawn in the picture's own pixels,
/// so it fits it however the picture is fitted in its box; nothing when
/// there is none to outline ([`Difference::outline`]).
///
/// [`Difference::outline`]: lightbox_core::difference::Difference::outline
fn outline(compared: &Compared) -> String {
    let (width, height) = (compared.version.width, compared.version.height);
    let Some(area) =
        (compared.difference).and_then(|difference| difference.outline((width, height)))
    else {
        return String::new();
    };
    format!(
        "<svg class=outline viewBox=\"0 0 {width} {height}\" preserveAspectRatio=\"xMidYMid meet\" aria-hidden=true>\
         <rect x={x} y={y} width={across} height={down}></rect></svg>",
        x = area.x,
        y = area.y,
        across = area.width,
        down = area.height,
    )
}

/// `version`'s size in pixels, with its scale past 1.
fn size(version: &Version) -> String {
    let (width, height) = (version.width, version.height);
    match version.scale {
        0 | 1 => format!("{width}×{height}"),
        scale => format!("{width}×{height} @{scale}x"),
    }
}

/// What a batch did, in words: how many images it made new, changed and
/// saw unchanged, and its clashes, those it had none of left out; and,
/// when a manifest named any, as many of screens' states.
fn counts(row: &BatchRow) -> String {
    let clashes = if row.clash == 1 { "clash" } else { "clashes" };
    let images = [
        (row.new, "new"),
        (row.changed, "changed"),
        (row.unchanged, "unchanged"),
        (row.clash, clashes),
    ];
    let mut counts = said(&images, "no images");
    if let Some(states) = &row.states {
        let states = [
            (states.new, "new"),
            (states.changed, "changed"),
            (states.unchanged, "unchanged"),
        ];
        let _ = write!(counts, "; screen states: {}", said(&states, "none"));
    }
    counts
}

/// Each count of `counts` past none, as "8 changed, 1 clash"; `none` when
/// every one is none.
fn said(counts: &[(u32, &str)], none: &str) -> String {
    let said: Vec<String> = counts
        .iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, word)| format!("{count} {word}"))
        .collect();
    if said.is_empty() {
        none.to_owned()
    } else {
        said.join(", ")
    }
}

/// `count` of `one`, its plural an added s: "1 variant", "3 variants".
fn plural(count: usize, one: &str) -> String {
    match count {
        1 => format!("1 {one}"),
        _ => format!("{count} {one}s"),
    }
}

/// A time in seconds since the epoch, which the script writes in the
/// reader's zone.
fn time(seconds: i64) -> String {
    format!("<time data-epoch={seconds}>{seconds}</time>")
}

/// `text` safe in HTML, in an element or a quoted attribute.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            character => escaped.push(character),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    /// The pages never ask in a browser dialog, on leaving either: what is
    /// written is kept as a draft (ADR 0014).
    #[test]
    fn the_script_opens_no_browser_dialog() {
        for dialog in [
            "prompt(",
            "confirm(",
            "alert(",
            "beforeunload",
            "onbeforeunload",
        ] {
            assert!(!super::SCRIPT.contains(dialog), "page.js uses {dialog}");
        }
    }

    /// A version drawn at 2 pixels to a point is shown at half its width,
    /// so its thumbnail packs twice the pixels to a CSS pixel: 832 of its
    /// 1200, by 2, is 1.3867.
    #[test]
    fn a_thumbnail_keeps_the_density_of_its_scale() {
        let version = super::Version {
            seq: 1,
            sha256: String::from("ab"),
            width: 1200,
            height: 900,
            scale: 2,
            batch: 1,
            created_at: 0,
            previous: None,
            verdict: None,
        };
        assert_eq!(
            super::scaled_down(&version, super::GRID),
            "srcset=\"/thumbnails/ab/832 1.3867x\""
        );
    }
}
