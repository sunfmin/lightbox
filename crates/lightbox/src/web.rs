//! The browse pages: each path's view read from the store
//! (`lightbox_service::browse`), answered as HTML, or as JSON under `/api`;
//! the blobs, whole or scaled down; and the page's own style and script, built into the binary.

use std::fmt::Write;

use agent_cli_runtime::{Refusal, Refused};
use lightbox_core::card::words;
use lightbox_core::deleted::Deleted;
use lightbox_core::language::DIMENSION;
use lightbox_core::thumbnail::{Width, widths};
use lightbox_core::view::POSTS;
use lightbox_core::view::{
    BatchPage, BatchRow, Batches, Clashed, Comment, Compared, Comparison, FlowShown, History,
    Inbox, Latest, Pending, PendingImage, Picture, Project, ProjectFlows, ProjectInbox, Projects,
    Receipt, ReviewRow, ScreenState, Shown, TextShown, Variant, Version,
};
use lightbox_core::{Change, Delivery, Geometry, Languages, Verdict};
use lightbox_service::{Process, browse, inbox, thumbnail};

mod cards;
mod deleted;
mod http;
mod receipt;

/// Every page's style.
const STYLE: &str = include_str!("web/page.css");

/// Every page's script: times in the reader's zone, the comparison's
/// overlay of the pixels that differ, and the review being written.
const SCRIPT: &str = include_str!("web/page.js");

/// What one path shows: as JSON, the view itself.
#[derive(serde::Serialize)]
#[serde(untagged)]
enum View {
    Inbox(Inbox),
    Projects(Projects),
    Batches(Batches),
    Flows(ProjectFlows),
    ProjectInbox(ProjectInbox),
    Deleted(Deleted),
    Batch(BatchPage),
    History(History),
    Comparison(Comparison),
    Receipt(Receipt),
}

/// An answer: its status, its content type and its body.
type Answered = (u16, &'static str, Vec<u8>);

/// A variant's dimensions by name.
type Variants = std::collections::BTreeMap<String, String>;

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
    use lightbox_core::Request::{self, Deliver, Submit, Undo};
    let answer = match serde_json::from_slice(&bytes) {
        Ok(
            request @ (Submit { .. } | Deliver { .. } | Undo { .. } | Request::Languages { .. }),
        ) => lightbox_service::answer(process, request),
        Ok(_) => lightbox_core::Answer::usage(String::from(
            "only `submit`, `deliver`, `undo` and `languages` are answered here",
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
    match read(process, path, query) {
        Ok(Some(view)) if api => (
            200,
            "application/json",
            serde_json::to_vec(&view).unwrap_or_default(),
        ),
        Ok(Some(view)) => (200, "text/html; charset=utf-8", html(&view).into_bytes()),
        Ok(None) => text(404, "nothing is at this path"),
        Err(refusal) => refused(refusal),
    }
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
    let branch = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("branch="))
        .map(unescaped)
        .unwrap_or_else(|| LINEAGE.to_owned());
    Ok(match parts.as_slice() {
        [""] => Some(View::Inbox(inbox::inbox(process)?)),
        ["projects"] => Some(View::Projects(browse::projects(process)?)),
        ["projects", project] => match id(project) {
            Some(project) => browse::batches(process, project)?.map(View::Batches),
            None => None,
        },
        ["projects", project, "flows"] => match id(project) {
            Some(project) => browse::flows(process, project, &branch)?.map(View::Flows),
            None => None,
        },
        ["projects", project, "inbox"] => match id(project) {
            Some(project) => inbox::project_inbox(process, project)?.map(View::ProjectInbox),
            None => None,
        },
        ["projects", project, "deleted"] => match id(project) {
            Some(project) => browse::deleted::page(process, project)?.map(View::Deleted),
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

/// `view` as a page.
fn html(view: &View) -> String {
    let mut body = String::new();
    let title = match view {
        View::Inbox(view) => inbox(&mut body, view),
        View::Projects(view) => projects(&mut body, view),
        View::Batches(view) => batches(&mut body, view),
        View::Flows(view) => project_flows(&mut body, view),
        View::ProjectInbox(view) => project_inbox(&mut body, view),
        View::Deleted(view) => deleted::page(&mut body, view),
        View::Batch(view) => batch(&mut body, view),
        View::History(view) => history(&mut body, view),
        View::Comparison(view) => comparison(&mut body, view),
        View::Receipt(view) => receipt::page(&mut body, view),
    };
    let aside = match view {
        View::Batch(view) => panel(&view.project, Some(view.batch.id), ON_ITS_PAGE),
        View::ProjectInbox(view) => panel(&view.project, None, ON_ITS_PAGE),
        View::Comparison(view) => panel(&view.project, Some(view.compared.version.batch), IN_PLACE),
        _ => String::new(),
    };
    let (reviewing, dialog) = if aside.is_empty() {
        ("", "")
    } else {
        (" class=reviewing", receipt::DIALOG)
    };
    format!(
        "<!doctype html><html lang=en data-thumbnails=\"{widths}\"><head><meta charset=utf-8>\
         <meta name=viewport content=\"width=device-width, initial-scale=1\">\
         <title>{title} · lightbox</title><link rel=stylesheet href=/page.css></head>\
         <body{reviewing}><main>{body}</main>{aside}{dialog}<script src=/page.js></script></body></html>",
        title = escape(&title),
        widths = widths(" "),
    )
}

/// How a page's pictures are commented on where it is open: a batch's and
/// an inbox's on each picture's own page, a comparison's in place.
const ON_ITS_PAGE: &str = "Nothing written yet. Give a picture a verdict, or open it to draw a box on it: \
                           each lands here, kept in this browser until you submit.";
const IN_PLACE: &str = "Nothing written yet. Drag across a picture to comment on a region, click it for a point, \
                        or give it a verdict: each lands here, kept in this browser until you submit.";

/// The review panel beside a page where `project`'s pictures are judged:
/// the project's one draft as records, what is not sent, the summary and
/// the submit button, which the script fills and wires (docs/design.md,
/// Layout). `batch`, the review a summary alone goes to; `start`, what it
/// says while empty.
fn panel(project: &Project, batch: Option<i64>, start: &str) -> String {
    let batch = batch
        .map(|batch| format!(" data-batch={batch}"))
        .unwrap_or_default();
    format!(
        "<aside id=review data-project={id} data-name=\"{name}\"{batch}>\
         <header><h2>Your review</h2><span class=edge></span>\
         <button type=button class=fold aria-expanded=true aria-label=\"Fold the review\">Fold</button></header>\
         <div class=records><p class=start>{start}</p><ol></ol></div>\
         <template class=verdicts><select data-of=image>{VERDICTS}</select><select data-of=text>{TEXT_VERDICTS}</select></template>\
         <footer><button type=button class=unsent aria-expanded=false>Nothing written yet</button>\
         <textarea name=summary rows=3 placeholder=\"The review's summary\" aria-label=\"The review's summary\"></textarea>\
         <p><button type=button class=submit>Submit the review</button> <output class=said></output></p></footer></aside>",
        id = project.id,
        name = escape(&project.project),
    )
}

/// The verdicts a picture takes, as a select's options.
const VERDICTS: &str = "<option value=\"\">no verdict</option><option value=pass>pass</option>\
                        <option value=needs_change>needs change</option>";

/// The verdicts a text item takes (ADR 0013), as a select's options.
const TEXT_VERDICTS: &str = "<option value=\"\">no verdict</option><option value=accept>accept</option>\
                             <option value=ignore>ignore</option>";

/// Where the script lists, by project, the comments this browser keeps
/// and has not sent yet, each linked to where they are submitted.
const UNSENT: &str = "<div id=unsent></div>";

/// The first page: each project with pictures waiting for the person's
/// verdict, as `lightbox inbox` answers it (ADR 0011): its title.
fn inbox(out: &mut String, view: &Inbox) -> String {
    let title = String::from("Waiting for you");
    out.push_str(
        "<nav><b>lightbox</b> / <a href=/projects>every project</a></nav><h1>Waiting for you</h1>",
    );
    out.push_str(UNSENT);
    if view.inbox.is_empty() {
        out.push_str(
            "<p>Nothing waits for you: every picture's latest version, and every text item, has your verdict.</p>",
        );
        return title;
    }
    out.push_str(
        "<p class=quiet>Each project with pictures or text items no review judged yet, those an agent waits on first, \
         then the one waiting longest: how many cards its inbox shows, one per flow with a picture waiting.</p>\
         <div class=rows><table><tr><th>Project<th>Waiting<th>The longest for</tr>",
    );
    for row in &view.inbox {
        let pending = [
            (row.cards, if row.cards == 1 { "card" } else { "cards" }),
            (
                row.clashes,
                if row.clashes == 1 { "clash" } else { "clashes" },
            ),
            (
                row.pending.text,
                if row.pending.text == 1 {
                    "text item"
                } else {
                    "text items"
                },
            ),
        ];
        let awaited = match row.awaited.len() {
            0 => String::new(),
            1 => String::from("<br><span class=\"badge awaited\">An agent waits</span>"),
            reviews => {
                format!(
                    "<br><span class=\"badge awaited\">An agent waits on {reviews} reviews</span>"
                )
            }
        };
        let _ = write!(
            out,
            "<tr><td><a href={page}>{name}</a>{awaited}<td>{counts}<td class=ago>{since}</tr>",
            page = escape(&row.page),
            name = escape(&row.project.project),
            counts = said(&pending, "no picture"),
            since = row.since.map(time).unwrap_or_default(),
        );
    }
    out.push_str("</table></div>");
    title
}

/// Every project on the machine: its title.
fn projects(out: &mut String, view: &Projects) -> String {
    nav(out, None, &[("every project", None)]);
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
            "<tr><td><a href=/projects/{id}>{name}</a><td class=count>{images}<td class=count>{batches}<td>{latest}</tr>",
            id = row.project.id,
            name = escape(&row.project.project),
            images = row.images,
            batches = row.batches,
            latest = row.latest.map(time).unwrap_or_default(),
        );
    }
    out.push_str("</table></div>");
    String::from("Projects")
}

/// A project's batches: its title.
fn batches(out: &mut String, view: &Batches) -> String {
    nav(out, Some(&view.project), &[]);
    let _ = write!(
        out,
        "<h1>{name}</h1><p><a href=/projects/{id}/inbox>Its inbox</a> <span class=quiet>what waits for your verdict</span> · <a href=/projects/{id}/flows>Its flows</a> <span class=quiet>each step's latest picture</span>{deleted}</p>",
        name = escape(&view.project.project),
        id = view.project.id,
        deleted = deleted::link(&view.project, view.deleted, " · "),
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
            text_item(out, text, false);
        }
    }
    view.project.project.clone()
}

/// A project's inbox: the reviews agents wait on, the text items, then
/// what waits as cards, one per flow (`cards`), and the clashes apart,
/// each as its comparison: its title.
fn project_inbox(out: &mut String, view: &ProjectInbox) -> String {
    let title = String::from("inbox");
    nav(out, Some(&view.project), &[(&title, None)]);
    out.push_str(
        "<h1>Waiting for your verdict</h1><p class=quiet>One card per flow with a picture whose latest version \
         no review judged, then each screen in no flow, then pictures no manifest named, by folder. \
         Open a card to see its steps; a picture opens its comparison, to comment on it. A verdict, pass or needs change, takes it off; \
         “Looked through” passes every picture of a card without a comment.</p>",
    );
    out.push_str(&deleted::link(&view.project, view.deleted, "<p>"));
    picker(out, &view.languages);
    if !view.awaited.is_empty() {
        out.push_str("<h2>An agent waits</h2><ol class=reviews>");
        for awaited in &view.awaited {
            let _ = write!(
                out,
                "<li><a href=/batches/{batch}>batch #{batch}</a> <span class=quiet>review #{review}, since {since}</span></li>",
                batch = awaited.batch,
                review = awaited.review,
                since = time(awaited.since),
            );
        }
        out.push_str("</ol>");
    }
    if !view.texts.is_empty() {
        out.push_str(
            "<h2>Text items</h2><p class=quiet>Expectations an agent wrote: accept one that holds, \
             ignore one that does not, saying why.</p>",
        );
        for text in &view.texts {
            text_item(out, text, true);
        }
    }
    if view.cards.is_empty() && view.clashes.is_empty() {
        let none = if view.texts.is_empty() {
            "Nothing waits."
        } else {
            "No picture waits."
        };
        let _ = write!(out, "<p class=quiet>{none}</p>");
        return title;
    }
    cards::all(out, &view.cards);
    if !view.clashes.is_empty() {
        let _ = write!(
            out,
            "<h2>Two pictures at one path</h2><p class=quiet>Each was rendered in another variant set than \
             the version it is measured against: not a change. {COMMENTING}</p>{ZOOM}"
        );
    }
    for image in &view.clashes {
        waiting(out, image);
    }
    title
}

/// A text item (ADR 0013): its title, where it came from, the version it is
/// about, its body as written, and its verdict; with `judging`, the
/// choice of its verdict and its note in the review being written.
fn text_item(out: &mut String, text: &TextShown, judging: bool) {
    let about = match &text.image {
        Some(image) => format!(
            ", about <a href=/images/{id}/versions/{seq}>{path} v{seq}</a>",
            id = image.image,
            seq = image.seq,
            path = escape(&image.path),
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
    if judging {
        let _ = write!(
            out,
            "<p><label>Verdict <select class=text-field data-field=verdict data-text={id} data-title=\"{title}\">{TEXT_VERDICTS}</select></label></p>\
             <p><input class=text-field data-field=note data-text={id} data-title=\"{title}\" placeholder=\"Why: an ignore needs it\"></p>",
            id = text.id,
            title = escape(&text.title),
        );
    } else if let Some(verdict) = text.verdict {
        let note = text.note.as_deref().unwrap_or_default();
        let _ = write!(
            out,
            "<p><span class=\"badge {word}\">{word}</span> {note}</p>",
            word = verdict.as_str(),
            note = escape(note),
        );
    } else {
        out.push_str("<p><span class=\"badge new\">waiting</span></p>");
    }
    out.push_str("</article>");
}

/// An image waiting for the person's verdict, as its comparison, to judge
/// and comment on in place.
fn waiting(out: &mut String, image: &PendingImage) {
    let version = &image.compared.version;
    let against = match &image.compared.baseline {
        Some(baseline) => format!("against v{}", baseline.seq),
        None => String::from("no baseline"),
    };
    let _ = write!(
        out,
        "<article class=waiting data-batch={batch}><h2><span class=\"badge {why}\">{why}</span> <span class=path>{path}</span></h2>\
             <p class=quiet>v{seq} from batch <a href=/batches/{batch}>#{batch}</a>, {against}, waiting since {since}. \
             <a href=/images/{id}/versions/{seq}>Its page</a>, with every comment on it</p>",
        batch = version.batch,
        why = pending(image.pending),
        path = escape(&image.path),
        seq = version.seq,
        since = time(image.since),
        id = image.image,
    );
    pair(out, image.image, &image.path, &image.compared, &[]);
    out.push_str("<p><label>Verdict ");
    choice(out, image.image, &image.path, version, version.batch);
    out.push_str("</label></p></article>");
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
         <p class=quiet>Only these are shown, in every project; the others fold behind a button. None ticked shows all.</p><p>"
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

/// Why an image waits, in a word.
fn pending(why: Pending) -> &'static str {
    match why {
        Pending::New => "new",
        Pending::Changed => "changed",
        Pending::Unjudged => "unjudged",
    }
}

/// A project's flows, each step with its latest picture on the branch
/// the page follows: its title.
fn project_flows(out: &mut String, view: &ProjectFlows) -> String {
    let title = String::from("flows");
    nav(out, Some(&view.project), &[(&title, None)]);
    let _ = write!(
        out,
        "<h1>Flows of {project}</h1><p class=quiet>The latest picture of each step on the branch <code>{branch}</code>",
        project = escape(&view.project.project),
        branch = escape(&view.branch),
    );
    match view.batch {
        Some(batch) => {
            let _ = write!(
                out,
                ", the flows as <a href=/batches/{batch}>#{batch}</a> declared them.</p>"
            );
        }
        None => out.push_str(": no batch on it declared flows.</p>"),
    }
    picker(out, &view.languages);
    for shown in &view.flows {
        flow(out, shown, None);
    }
    title
}

/// One flow's heading, its name and description, and its strip.
fn flow(out: &mut String, flow: &FlowShown, batch: Option<i64>) {
    let _ = write!(
        out,
        "<h2>{name}</h2><p class=quiet>{description}</p>",
        name = escape(&flow.name),
        description = escape(&flow.description),
    );
    strip(out, flow, batch);
}

/// A flow's strip: its steps in order, each numbered, with its picture;
/// a picture `batch` rendered is marked when it is new or changed, and
/// takes a verdict in its review (none: in the review of the batch that
/// made each version). Under a step, the states off the main line an
/// inbox's card folds there, each fold opening a row of its own.
fn strip(out: &mut String, flow: &FlowShown, batch: Option<i64>) {
    let commons: Vec<&Variants> = flow.variant.iter().chain(&flow.beside).collect();
    let steps: Vec<Place<'_>> = (flow.steps.iter().enumerate())
        .map(|(at, step)| Place {
            number: Some(at + 1),
            name: step.step.name.clone(),
            description: &step.step.description,
            picture: match &step.picture {
                Picture::Rendered { rendered } => Pictured::Rendered(rendered),
                Picture::Latest { latest } => Pictured::Latest(latest),
                Picture::Gap => Pictured::Gap,
            },
            others: &step.others,
        })
        .collect();
    out.push_str("<div class=flow>");
    places(out, &steps, &commons, batch);
    for (at, step) in flow.steps.iter().enumerate() {
        if step.others.is_empty() {
            continue;
        }
        let _ = write!(
            out,
            "<div class=off data-under={number} hidden><p class=quiet>Under step {number}, {name}: its screen's other states</p>",
            number = at + 1,
            name = escape(&step.step.name),
        );
        let others: Vec<Place<'_>> = step.others.iter().map(Place::state).collect();
        places(out, &others, &commons, batch);
        out.push_str("</div>");
    }
    out.push_str("</div>");
}

/// One place of a strip: a flow's step, numbered, or a state no step is,
/// named in words; its picture, its description, and the states folded
/// under it.
struct Place<'a> {
    number: Option<usize>,
    name: String,
    description: &'a str,
    picture: Pictured<'a>,
    others: &'a [ScreenState],
}

/// A place's picture, borrowed: a step's [`Picture`], or a state's own.
#[derive(Clone, Copy)]
enum Pictured<'a> {
    Rendered(&'a ScreenState),
    Latest(&'a Latest),
    Gap,
}

impl<'a> Place<'a> {
    /// A state no step is, unnumbered, named in words.
    fn state(state: &'a ScreenState) -> Self {
        Place {
            number: None,
            name: words(&state.state),
            description: "",
            picture: Pictured::Rendered(state),
            others: &[],
        }
    }
}

/// `places` side by side, rows level: above each picture its number,
/// name, and new or changed; the picture; under it its description, its
/// screen and state, and its variants; then the fold of its other states.
fn places(out: &mut String, places: &[Place<'_>], commons: &[&Variants], batch: Option<i64>) {
    out.push_str("<ol class=strip>");
    for place in places {
        let together = match place.picture {
            Pictured::Rendered(rendered) => 1 + rendered.beside.len(),
            Pictured::Latest(latest) => 1 + latest.beside.len(),
            Pictured::Gap => 1,
        };
        let (marked, badge) = match place.picture {
            Pictured::Rendered(rendered) if rendered.outcome != Change::Unchanged => (
                " marked",
                format!(
                    " <span class=\"badge {outcome}\">{outcome}</span>{amount}",
                    outcome = rendered.outcome.as_str(),
                    amount = amount(representative(rendered)),
                ),
            ),
            Pictured::Gap => (" gap", String::new()),
            _ => ("", String::new()),
        };
        let number = place
            .number
            .map(|number| format!("<b class=number>{number}</b> "))
            .unwrap_or_default();
        let _ = write!(
            out,
            "<li class=\"step{marked}\" style=\"--together:{together}\"><p>{number}<b>{name}</b>{badge}</p>",
            name = escape(&place.name),
        );
        let description = if place.description.is_empty() {
            String::new()
        } else {
            format!("{}<br>", escape(place.description))
        };
        match place.picture {
            Pictured::Rendered(rendered) => {
                screen_state(out, rendered, batch, commons, Some(&description));
            }
            Pictured::Latest(latest) => {
                for (at, variant) in std::iter::once(&latest.variant)
                    .chain(&latest.beside)
                    .enumerate()
                {
                    let caption = if at == 0 { description.as_str() } else { "" };
                    earlier(out, variant, latest.batch, commons, caption);
                }
            }
            Pictured::Gap => {
                let _ = write!(
                    out,
                    "<figure><figcaption>{description}No picture of this step yet: no render test draws it.</figcaption></figure>",
                );
            }
        }
        fold(out, place);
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

/// The fold of the states under `place`, with how many and how many of
/// them are new or changed, which opens their row; nothing for none.
fn fold(out: &mut String, place: &Place<'_>) {
    let (Some(number), false) = (place.number, place.others.is_empty()) else {
        return;
    };
    let waiting = (place.others.iter())
        .filter(|state| state.outcome != Change::Unchanged)
        .count();
    let changed = match waiting {
        0 => String::new(),
        waiting => format!(", <span class=\"badge changed\">{waiting} new or changed</span>"),
    };
    let _ = write!(
        out,
        "<details class=fold data-under={number}><summary>{others}{changed}</summary></details>",
        others = plural(place.others.len(), "other state"),
    );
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
         <figcaption>{caption}{label}<span class=quiet>v{seq}, from batch</span> <a href=/batches/{batch}>#{batch}</a></figcaption></figure>",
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
fn batch(out: &mut String, view: &BatchPage) -> String {
    let row = &view.batch;
    let title = format!("batch #{}", row.id);
    nav(out, Some(&view.project), &[(&title, None)]);
    let _ = write!(
        out,
        "<h1>{title}</h1><p class=quiet>Submitted {time} by {by}, on <code>{branch}</code> at <code>{commit}</code>, from <code>{worktree}</code></p><p>{counts}</p>",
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
        counts = counts(row),
    );
    picker(out, &view.languages);
    clashes(out, &view.clashes, row.id);
    for shown in &view.flows {
        flow(out, shown, Some(row.id));
    }
    for screen in &view.screens {
        let _ = write!(out, "<h2>{}</h2><div class=grid>", escape(&screen.screen));
        for state in &screen.states {
            screen_state(out, state, Some(row.id), &[], None);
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
            card(out, shown, Some(row.id), "");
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
    submitted(out, &view.reviews);
    title
}

/// The reviews submitted, each with where it went: the issue it was
/// delivered as, or why it was not, and its receipt to open. The section
/// is there with none too: the script reads it anew once one is submitted.
fn submitted(out: &mut String, reviews: &[ReviewRow]) {
    out.push_str("<section id=reviews>");
    if !reviews.is_empty() {
        out.push_str("<h2>Reviews submitted</h2><ol class=reviews>");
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
            "<li><span class=\"badge {state}\">{said}</span> {went} \
             <span class=quiet>review #{id}, {time}</span> \
             <a href=/reviews/{id}>What you submitted</a><br>{summary}</li>",
            state = review.delivery.parts().0,
            said = review.delivery.parts().0.replace('_', " "),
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

/// The choice of `version` of image `image`, at `path`, judged in batch
/// `batch`: its verdict in the review being written, for the script; its
/// verdict in the latest review that judged it beside.
fn choice(out: &mut String, image: i64, path: &str, version: &Version, batch: i64) {
    let _ = write!(
        out,
        "<select class=verdict {about}>{VERDICTS}</select>{now}",
        about = about(image, path, version, batch),
        now = verdict(version.verdict),
    );
}

/// What the draft keeps of a version judged or commented on, as an
/// element's attributes: which version, of which image at which path, its
/// picture and size, for the panel's record of it, and the batch it is
/// judged in, which its review is of.
fn about(image: i64, path: &str, version: &Version, batch: i64) -> String {
    format!(
        "data-image={image} data-version={seq} data-path=\"{path}\" data-sha256={sha} \
         data-width={width} data-height={height} data-batch={batch}",
        seq = version.seq,
        path = escape(path),
        sha = version.sha256,
        width = version.width,
        height = version.height,
    )
}

/// A verdict a review gave, as a badge; nothing for none.
fn verdict(verdict: Option<Verdict>) -> String {
    match verdict {
        Some(verdict) => format!(
            " <span class=\"badge {class}\">{word}</span>",
            class = verdict.as_str(),
            word = verdict.as_str().replace('_', " "),
        ),
        None => String::new(),
    }
}

/// One image of batch `batch` (none: of the batch that made its version):
/// its thumbnail, linked to its comparison in the batch's review, and its
/// verdict there; `note`, HTML, before the verdict.
fn card(out: &mut String, shown: &Shown, batch: Option<i64>, note: &str) {
    let version = &shown.compared.version;
    let batch = batch.unwrap_or(version.batch);
    let changed = changed(shown.outcome, &shown.compared);
    let _ = write!(
        out,
        "<figure><a href=/images/{image}/versions/{seq}?batch={batch}>{img}</a>\
         <figcaption><span class=\"badge {outcome}\">{outcome}</span>{amount} <span class=path>{path}</span><br>\
         <span class=quiet>v{seq}, {size}</span> <a href=/images/{image}>history</a><br>",
        image = shown.image,
        seq = version.seq,
        img = thumbnail(version, GRID, changed),
        outcome = shown.outcome.as_str(),
        amount = amount(changed),
        path = escape(&shown.path),
        size = size(version),
    );
    out.push_str(note);
    choice(out, shown.image, &shown.path, version, batch);
    out.push_str("</figcaption></figure>");
}

/// The pictures of batch `batch` that were a clash, first and apart from
/// the others: each a card, captioned with its variant set and that of
/// the version it was measured against.
fn clashes(out: &mut String, clashes: &[Clashed], batch: i64) {
    if clashes.is_empty() {
        return;
    }
    out.push_str(
        "<h2>Two pictures at one path</h2><p class=quiet>Each was rendered in another variant set than \
         the version it is measured against: not a change. Give each variant set a path of its own.</p>\
         <div class=grid>",
    );
    for clashed in clashes {
        let sets = format!(
            "<span class=quiet>Rendered {variants}, measured against {against}</span><br>",
            variants = escape(&values(&clashed.clash.variants)),
            against = escape(&values(&clashed.clash.against)),
        );
        card(out, &clashed.shown, Some(batch), &sets);
    }
    out.push_str("</div>");
}

/// One state of a screen: its representative picture, captioned with the
/// state, and every variant in a matrix that opens on a click, each with
/// what the batch did to it and its verdict, those folded behind a button
/// of their own; then the picture in each further language the person
/// chose. Each is labelled when a flow's step in none of its `commons`.
/// In a strip (`strip`, HTML, its description) the state and what the
/// batch did are above it, not in its caption. `batch` as [`card`]'s.
fn screen_state(
    out: &mut String,
    state: &ScreenState,
    batch: Option<i64>,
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
                "<span class=\"badge {outcome}\">{outcome}</span>{amount} <b>{state}</b><br>",
                outcome = outcome.as_str(),
                amount = amount(changed),
                state = escape(&state.state),
            ),
        };
        let fitted = if strip.is_some() { STRIP } else { GRID };
        let _ = write!(
            out,
            "<figure><a href=/images/{image}/versions/{seq}?batch={batch}>{img}</a>\
             <figcaption>{named}{label}<span class=quiet>{values}</span>",
            image = variant.shown.image,
            seq = version.seq,
            batch = batch.unwrap_or(version.batch),
            img = thumbnail(version, fitted, changed),
            label = other(&variant.variant, commons),
            values = escape(&values(&variant.variant)),
        );
        if place == 0 {
            every_variant(out, state, batch);
        }
        out.push_str("</figcaption></figure>");
    }
}

/// Every variant of `state`, closed until pressed: those in the languages
/// shown in a matrix, those folded as cards behind a button.
fn every_variant(out: &mut String, state: &ScreenState, batch: Option<i64>) {
    let (folded, open): (Vec<_>, Vec<_>) =
        (state.variants.iter().enumerate()).partition(|(at, _)| state.folded.contains(at));
    let open: Vec<&Variant> = open.into_iter().map(|(_, variant)| variant).collect();
    if !open.is_empty() {
        matrix(out, &open, batch);
    }
    if !folded.is_empty() {
        let _ = write!(
            out,
            "<details class=others><summary>{}</summary><div class=grid>",
            others(folded.iter().map(|(_, variant)| &variant.variant)),
        );
        for (_, variant) in folded {
            let note = format!("<b>{}</b><br>", escape(&values(&variant.variant)));
            card(out, &variant.shown, batch, &note);
        }
        out.push_str("</div></details>");
    }
}

/// `variants` of one state in a table that opens on a click: each one's
/// dimensions, what batch `batch` did to it, and its verdict.
fn matrix(out: &mut String, variants: &[&Variant], batch: Option<i64>) {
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
        let batch = batch.unwrap_or(version.batch);
        let _ = write!(
            out,
            "<td><span class=\"badge {outcome}\">{outcome}</span>\
             <td><a href=/images/{image}/versions/{seq}?batch={batch} title=\"{path}\">v{seq}</a><td>",
            outcome = shown.outcome.as_str(),
            image = shown.image,
            seq = version.seq,
            path = escape(&shown.path),
        );
        choice(out, shown.image, &shown.path, version, batch);
        out.push_str("</tr>");
    }
    out.push_str("</table></details>");
}

/// A variant's values, in its dimensions' order, as a caption names them.
fn values(variant: &Variants) -> String {
    let values: Vec<&str> = variant.values().map(String::as_str).collect();
    values.join(", ")
}

/// An image's history: its title.
fn history(out: &mut String, view: &History) -> String {
    nav(out, Some(&view.project), &[(&view.path, None)]);
    let _ = write!(out, "<h1>{}</h1><div class=grid>", escape(&view.path));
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
             <figcaption><b>v{seq}</b> <span class=quiet>from batch</span> <a href=/batches/{batch}>#{batch}</a><span class=quiet>, {against}</span><br>\
             <span class=quiet>{time}</span></figcaption></figure>",
            image = view.image,
            seq = version.seq,
            img = thumbnail(version, GRID, Some(compared)),
            time = time(version.created_at),
            batch = version.batch,
        );
    }
    out.push_str("</div>");
    view.path.clone()
}

/// The comparison's choice of scale: each picture fitted to its column's
/// width (the page scrolls down for a tall one), or at its actual size,
/// a picture its manifest scaled at its pixels over its scale.
const ZOOM: &str = "<p><button type=button class=zoom aria-pressed=false>Actual size</button></p>";

/// A version beside its baseline, side by side and overlaid, its comments
/// and the review being written of it: its title.
fn comparison(out: &mut String, view: &Comparison) -> String {
    let Compared {
        version, baseline, ..
    } = &view.compared;
    let history = format!("/images/{}", view.image);
    let title = format!("{} v{}", view.path, version.seq);
    nav(
        out,
        Some(&view.project),
        &[
            (&view.path, Some(&history)),
            (&format!("v{}", version.seq), None),
        ],
    );
    let _ = write!(out, "<h1>{}</h1>", escape(&title));
    match baseline {
        None => out.push_str("<p class=quiet>The first version: it has no baseline.</p>"),
        Some(baseline) => {
            let why = match baseline.verdict {
                Some(Verdict::Pass) => "the latest version marked pass",
                _ => "the previous version: none before it is marked pass",
            };
            let _ = write!(
                out,
                "<p class=quiet>Its baseline is v{base}, {why}.{how_much}</p>",
                base = baseline.seq,
                how_much = how_much(Some(&view.compared))
                    .map_or_else(String::new, |said| format!(" {said}.")),
            );
        }
    }
    out.push_str(ZOOM);
    pair(out, view.image, &view.path, &view.compared, &view.comments);
    let _ = write!(out, "<p class=quiet>{COMMENTING}</p><p><label>Verdict ");
    choice(out, view.image, &view.path, version, version.batch);
    out.push_str("</label></p>");
    if !view.comments.is_empty() {
        out.push_str("<h2>Comments</h2><ol class=comments>");
        for comment in &view.comments {
            remark(out, comment);
        }
        out.push_str("</ol>");
    }
    submitted(out, &view.reviews);
    title
}

/// Image `image`'s version, at `path`, beside its baseline, side by side
/// and overlaid with the pixels that differ marked; the version is the one
/// to comment on, marked with those of `comments` made on it.
fn pair(out: &mut String, image: i64, path: &str, compared: &Compared, comments: &[Comment]) {
    let Compared {
        version, baseline, ..
    } = compared;
    let new = figure(
        version,
        &format!("This version, v{}", version.seq),
        Some((image, path, comments, &outline(compared))),
    );
    match baseline {
        None => {
            let _ = write!(out, "<div class=\"pair alone\">{new}</div>");
        }
        Some(baseline) => {
            let _ = write!(
                out,
                "<div class=pair>{old}{new}<figure><canvas class=diff data-base=/blobs/{base_sha} data-new=/blobs/{sha} data-scale={scale}></canvas>\
                 <figcaption><b>Overlaid</b><br><span class=quiet>The pixels that differ, in the pencil. <output></output></span></figcaption></figure></div>",
                old = figure(baseline, &format!("Baseline, v{}", baseline.seq), None),
                base_sha = baseline.sha256,
                sha = version.sha256,
                scale = version.scale,
            );
        }
    }
}

/// How a comment is made on a version's image.
const COMMENTING: &str = "Drag across this version's image to comment on a region, click it to comment on a point; Escape cancels.";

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
    let state = comment.state.as_str();
    let _ = write!(
        out,
        "<li><span class=\"badge {state}\">{state}</span> {text} \
         <span class=quiet>on v{seq} {place}, review #{review}</span>",
        text = escape(&comment.text),
        seq = comment.version,
        review = comment.review,
    );
    if let Some(note) = &comment.note {
        let _ = write!(out, "<br><span class=note>Agent: {}</span>", escape(note));
    }
    out.push_str("</li>");
}

/// `version`'s image, captioned `caption`; with `annotated`, its image's
/// id and path and the comments on it, it is the version reviewed, marked
/// with those on it, to comment on, in a review of the batch that made it,
/// and drawn over with its last, HTML (the box it differs in).
fn figure(
    version: &Version,
    caption: &str,
    annotated: Option<(i64, &str, &[Comment], &str)>,
) -> String {
    let mut image = format!("<img loading=lazy {} alt=\"\">", source(version));
    if let Some((id, path, comments, over)) = annotated {
        image = format!(
            "<div class=annotate {about}><img loading=lazy {src} alt=\"\" draggable=false>",
            about = about(id, path, version, version.batch),
            src = source(version),
        );
        for (number, comment) in comments.iter().enumerate() {
            if comment.version == version.seq {
                mark(&mut image, comment.geometry, version, number + 1);
            }
        }
        image.push_str(over);
        image.push_str("</div>");
    }
    format!(
        "<figure>{image}<figcaption><b>{caption}</b><br><span class=quiet>{size}, {time}</span></figcaption></figure>",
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
/// strip, `--step-wide` by 9:16; on a card, a lone column just short of
/// two (`--card`) by 9:16.
const GRID: (u32, u32) = (416, 520);
const STRIP: (u32, u32) = (280, 498);
const COVER: (u32, u32) = (496, 882);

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

/// The trail to the page: projects, `project`, then each of `after`,
/// linked where it has a link.
fn nav(out: &mut String, project: Option<&Project>, after: &[(&str, Option<&str>)]) {
    out.push_str("<nav><a href=/>lightbox</a>");
    if let Some(project) = project {
        let _ = write!(
            out,
            " / <a href=/projects/{}>{}</a>",
            project.id,
            escape(&project.project)
        );
    }
    for (name, link) in after {
        match link {
            Some(link) => {
                let _ = write!(out, " / <a href={link}>{}</a>", escape(name));
            }
            None => {
                let _ = write!(out, " / {}", escape(name));
            }
        }
    }
    out.push_str("</nav>");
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
