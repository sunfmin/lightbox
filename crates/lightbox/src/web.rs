//! The browse pages: each path's view read from the store
//! (`lightbox_service::browse`), answered as HTML, or as JSON under `/api`;
//! the blobs; and the page's own style and script, built into the binary.

use std::fmt::Write;

use agent_cli_runtime::{Refusal, Refused};
use lightbox_core::view::{
    BatchPage, BatchRow, Batches, Compared, Comparison, History, Project, Projects, Shown, Version,
};
use lightbox_service::{Process, browse};

/// Every page's style.
const STYLE: &str = include_str!("web/page.css");

/// Every page's script: times in the reader's zone, and the comparison's
/// overlay of the pixels that differ.
const SCRIPT: &str = include_str!("web/page.js");

/// What one path shows.
enum View {
    Projects(Projects),
    Batches(Batches),
    Batch(BatchPage),
    History(History),
    Comparison(Comparison),
}

/// An answer: its status, its content type and its body.
type Answered = (u16, &'static str, Vec<u8>);

/// Answers `request`, a browser's, from `process`'s store.
pub fn answer(process: &Process, request: tiny_http::Request) {
    let (status, content_type, body) = answered(process, request.method(), request.url());
    let header = tiny_http::Header::from_bytes("Content-Type", content_type)
        .expect("a content type of ASCII");
    let response = tiny_http::Response::from_data(body)
        .with_status_code(status)
        .with_header(header);
    // A browser that left has no one to answer.
    let _ = request.respond(response);
}

/// What `method url` answers.
fn answered(process: &Process, method: &tiny_http::Method, url: &str) -> Answered {
    use tiny_http::Method::{Get, Head};
    if !matches!(method, Get | Head) {
        return text(405, "a page is only read: GET it");
    }
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    match path {
        "/page.css" => return (200, "text/css; charset=utf-8", STYLE.into()),
        "/page.js" => return (200, "text/javascript; charset=utf-8", SCRIPT.into()),
        _ => {}
    }
    if let Some(sha256) = path.strip_prefix("/blobs/") {
        return match browse::blob(process, sha256) {
            Ok(Some(bytes)) => {
                let media = lightbox_core::media_type(&bytes);
                (200, media.unwrap_or("application/octet-stream"), bytes)
            }
            Ok(None) => text(404, "no version is this blob"),
            Err(refusal) => refused(refusal),
        };
    }
    let (api, path) = match path.strip_prefix("/api") {
        Some(path) => (true, path),
        None => (false, path),
    };
    let all = query.split('&').any(|pair| pair == "all=1");
    match read(process, path, all) {
        Ok(Some(view)) if api => (200, "application/json", json(&view)),
        Ok(Some(view)) => (200, "text/html; charset=utf-8", html(&view).into_bytes()),
        Ok(None) => text(404, "nothing is at this path"),
        Err(refusal) => refused(refusal),
    }
}

/// The view at `path`; none when nothing is there.
fn read(process: &Process, path: &str, all: bool) -> Result<Option<View>, Refusal> {
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    let id = |part: &str| part.parse::<i64>().ok();
    Ok(match parts.as_slice() {
        [""] | ["projects"] => Some(View::Projects(browse::projects(process)?)),
        ["projects", project] => match id(project) {
            Some(project) => browse::batches(process, project)?.map(View::Batches),
            None => None,
        },
        ["batches", batch] => match id(batch) {
            Some(batch) => browse::batch(process, batch, all)?.map(View::Batch),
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

/// `view` as JSON.
fn json(view: &View) -> Vec<u8> {
    let json = match view {
        View::Projects(view) => serde_json::to_vec(view),
        View::Batches(view) => serde_json::to_vec(view),
        View::Batch(view) => serde_json::to_vec(view),
        View::History(view) => serde_json::to_vec(view),
        View::Comparison(view) => serde_json::to_vec(view),
    };
    json.unwrap_or_default()
}

/// `view` as a page.
fn html(view: &View) -> String {
    let mut body = String::new();
    let title = match view {
        View::Projects(view) => projects(&mut body, view),
        View::Batches(view) => batches(&mut body, view),
        View::Batch(view) => batch(&mut body, view),
        View::History(view) => history(&mut body, view),
        View::Comparison(view) => comparison(&mut body, view),
    };
    format!(
        "<!doctype html><html lang=en><head><meta charset=utf-8>\
         <meta name=viewport content=\"width=device-width, initial-scale=1\">\
         <title>{title} · lightbox</title><link rel=stylesheet href=/page.css></head>\
         <body><main>{body}</main><script src=/page.js></script></body></html>",
        title = escape(&title)
    )
}

/// The first page, every project: its title.
fn projects(out: &mut String, view: &Projects) -> String {
    out.push_str("<nav>lightbox</nav><h1>Projects</h1>");
    if view.projects.is_empty() {
        out.push_str(
            "<p class=quiet>No images yet: <code>lightbox add</code> records a render's.</p>",
        );
    }
    out.push_str("<table><tr><th>Project<th>Images<th>Batches<th>Latest</tr>");
    for row in &view.projects {
        let _ = write!(
            out,
            "<tr><td><a href=/projects/{id}>{name}</a><td>{images}<td>{batches}<td>{latest}</tr>",
            id = row.project.id,
            name = escape(&row.project.project),
            images = row.images,
            batches = row.batches,
            latest = row.latest.map(time).unwrap_or_default(),
        );
    }
    out.push_str("</table>");
    String::from("Projects")
}

/// A project's batches: its title.
fn batches(out: &mut String, view: &Batches) -> String {
    nav(out, Some(&view.project), &[]);
    let _ = write!(out, "<h1>{}</h1><table>", escape(&view.project.project));
    out.push_str("<tr><th>Batch<th>Submitted<th>Branch<th>By<th>Images</tr>");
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
    out.push_str("</table>");
    view.project.project.clone()
}

/// A batch's images by directory: its title.
fn batch(out: &mut String, view: &BatchPage) -> String {
    let row = &view.batch;
    let title = format!("batch #{}", row.id);
    nav(out, Some(&view.project), &[(&title, None)]);
    let _ = write!(
        out,
        "<h1>{title}</h1><p class=quiet>{time} · {by} · {branch} {commit} · <code>{worktree}</code><br>{counts}</p>",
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
    for directory in &view.directories {
        let name = match directory.directory.as_str() {
            "" => "(the repo's root)",
            name => name,
        };
        let _ = write!(out, "<h2>{}</h2><div class=grid>", escape(name));
        for shown in &directory.images {
            card(out, shown);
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
                "<p class=quiet>{folded} unchanged, folded: <a href=?all=1>show them</a></p>"
            );
        }
    }
    title
}

/// One image of a batch: its thumbnail, linked to its comparison.
fn card(out: &mut String, shown: &Shown) {
    let version = &shown.version;
    let _ = write!(
        out,
        "<figure><a href=/images/{image}/versions/{seq}><img loading=lazy src=/blobs/{sha} alt=\"\"></a>\
         <figcaption><span class=\"badge {outcome}\">{outcome}</span> {path} \
         <span class=quiet>v{seq} · {width}×{height}</span> <a href=/images/{image}>history</a></figcaption></figure>",
        image = shown.image,
        seq = version.seq,
        sha = version.sha256,
        outcome = shown.outcome.as_str(),
        path = escape(&shown.path),
        width = version.width,
        height = version.height,
    );
}

/// An image's history: its title.
fn history(out: &mut String, view: &History) -> String {
    nav(out, Some(&view.project), &[(&view.path, None)]);
    let _ = write!(out, "<h1>{}</h1><div class=grid>", escape(&view.path));
    for Compared { version, baseline } in &view.versions {
        let against = match baseline {
            Some(baseline) => format!("against v{}", baseline.seq),
            None => String::from("the first version"),
        };
        let _ = write!(
            out,
            "<figure><a href=/images/{image}/versions/{seq}><img loading=lazy src=/blobs/{sha} alt=\"\"></a>\
             <figcaption>v{seq} · {time} · <a href=/batches/{batch}>#{batch}</a> · {against}</figcaption></figure>",
            image = view.image,
            seq = version.seq,
            sha = version.sha256,
            time = time(version.created_at),
            batch = version.batch,
        );
    }
    out.push_str("</div>");
    view.path.clone()
}

/// A version beside its baseline, side by side and overlaid: its title.
fn comparison(out: &mut String, view: &Comparison) -> String {
    let Compared { version, baseline } = &view.compared;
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
    let Some(baseline) = baseline else {
        out.push_str("<p class=quiet>The first version: it has no baseline.</p>");
        let _ = write!(
            out,
            "<div class=pair>{}</div>",
            figure(version, "this version")
        );
        return title;
    };
    let _ = write!(
        out,
        "<p class=quiet>Its baseline is v{base}, the previous version: none is marked pass.</p>\
         <div class=pair>{old}{new}</div>\
         <h2>Overlaid</h2><p class=quiet><output for=diff></output> The pixels that differ are red.</p>\
         <canvas id=diff data-base=/blobs/{base_sha} data-new=/blobs/{sha}></canvas>",
        base = baseline.seq,
        old = figure(baseline, &format!("baseline, v{}", baseline.seq)),
        new = figure(version, &format!("this version, v{}", version.seq)),
        base_sha = baseline.sha256,
        sha = version.sha256,
    );
    title
}

/// `version`'s image, captioned `caption`.
fn figure(version: &Version, caption: &str) -> String {
    format!(
        "<figure><img src=/blobs/{sha} alt=\"\"><figcaption>{caption} · {width}×{height} · {time}</figcaption></figure>",
        sha = version.sha256,
        caption = escape(caption),
        width = version.width,
        height = version.height,
        time = time(version.created_at),
    )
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

/// What a batch did: how many images it made new, changed and saw unchanged.
fn counts(row: &BatchRow) -> String {
    format!(
        "{} new · {} changed · {} unchanged",
        row.new, row.changed, row.unchanged
    )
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
