//! The desk, `serve`'s one page: its view read from the store
//! (`lightbox_service::inbox`), answered as HTML, or as JSON under `/api`;
//! what it reads once a thing on it is opened; the blobs, whole or scaled
//! down; and its own style and scripts, built into the binary.

use agent_cli_runtime::{Refusal, Refused};
use lightbox_core::card::words;
use lightbox_core::desk::{Desk, went};
use lightbox_core::display::Language;
use lightbox_core::thumbnail::{Width, widths};
use lightbox_core::view::POSTS;
use lightbox_service::inbox::{self, Asked};
use lightbox_service::{Process, browse, settings, thumbnail};

mod desk;
mod http;
mod receipt;
mod words;

use words::{fill, say};

/// The page's style.
const STYLE: &str = include_str!("web/page.css");

/// The page's first script: times in the reader's zone, the receipts, and
/// the review being written.
const SCRIPT: &str = include_str!("web/page.js");

/// The desk's script (ADR 0021), after the page's, whose helpers it uses.
const DESK: &str = include_str!("web/desk.js");

/// Where the person is in each project, as their browser keeps it.
const PLACES: &str = include_str!("web/places.js");

/// An answer: its status, its content type and its body.
type Answered = (u16, &'static str, Vec<u8>);

/// Answers each request `client`, a browser's connection, sends, from
/// `process`'s store, on this thread, holding `initial` for the first
/// request and acquiring a fresh guard via `acquire` for each subsequent
/// keep-alive request until `draining` is set, the connection idles out, or
/// the client closes.
pub fn converse<G>(
    process: &Process,
    client: std::net::TcpStream,
    draining: &std::sync::atomic::AtomicBool,
    initial: G,
    acquire: impl Fn() -> G,
) {
    http::converse(client, draining, initial, acquire, |head, body| {
        respond(process, head, body)
    });
}

/// Validates request headers (`Host`, `Sec-Fetch-Site`, `Origin`, and
/// `Content-Type` on `POST /api/*`) before dispatching to [`post`] or
/// [`answered`].
fn respond(process: &Process, head: &http::Head, body: &mut dyn std::io::Read) -> Answered {
    if !head.host_ok {
        return json_error(403, "Host header must be loopback");
    }
    if head.cross_site {
        return json_error(403, "cross-site requests are refused");
    }
    if !head.origin_ok {
        return json_error(403, "Origin header must be loopback");
    }
    if head.method == "POST" && POSTS.contains(&head.target.as_str()) {
        let is_json = !head.duplicate_content_type
            && head
                .content_type
                .as_deref()
                .is_some_and(lightbox_core::view::is_json);
        if !is_json {
            return json_error(415, "Content-Type must be application/json");
        }
        if head.length > REVIEW_LIMIT {
            return json_error(413, "a review is at most 1 MiB");
        }
        post(process, body)
    } else {
        answered(process, &head.method, &head.target)
    }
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
        return json_error(400, "the review could not be read");
    }
    if bytes.len() as u64 > REVIEW_LIMIT {
        return json_error(413, "a review is at most 1 MiB");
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
    let html = |html: String| ("text/html; charset=utf-8", html);
    let read = match path.strip_prefix("/api") {
        Some(path) => opened(process, path, query)
            .map(|json| json.map(|json| ("application/json", json.to_string()))),
        None if path == "/" => desk(process, query).map(|view| view.map(|view| html(page(&view)))),
        // What the script lays over the desk of a review submitted.
        None => match path.strip_prefix("/receipts/").map(str::parse) {
            Some(Ok(review)) => receipt::receipt(process, review).and_then(|view| {
                let language = settings::display(process, None, None, None, None)?.language;
                Ok(view.map(|view| html(receipt::drawn(&view, language))))
            }),
            _ => Ok(None),
        },
    };
    match read {
        Ok(Some((media, body))) => (200, media, body.into_bytes()),
        Ok(None) => text(404, "nothing is at this path"),
        Err(refusal) => refused(refusal),
    }
}

/// The desk the query `query` asks for; none for a batch the store does not
/// hold.
fn desk(process: &Process, query: &str) -> Result<Option<Desk>, Refusal> {
    let asked = |name: &str| {
        let mut pairs = query.split('&').filter_map(|pair| pair.split_once('='));
        pairs.find_map(|(asked, value)| (asked == name).then_some(value))
    };
    let asked = match asked("batch").map(str::parse) {
        Some(Ok(id)) => Asked::Batch {
            id,
            all: asked("all") == Some("1"),
            image: asked("image").and_then(|image| image.parse().ok()),
        },
        Some(Err(_)) => return Ok(None),
        None => Asked::Project(asked("project").and_then(|project| project.parse().ok())),
    };
    inbox::desk(process, asked)
}

/// The JSON at `path` under `/api`: the desk's view, the query `query`
/// asking as its address does, and what the desk reads once a thing on it is
/// opened: what lies behind a picture, what is deleted of a project, its text
/// items judged; and a review submitted. None for any other path.
fn opened(
    process: &Process,
    path: &str,
    query: &str,
) -> Result<Option<serde_json::Value>, Refusal> {
    let parts: Vec<&str> = path.split('/').skip(1).collect();
    Ok(match parts.as_slice() {
        [""] => desk(process, query)?.map(|view| serde_json::json!(view)),
        ["reviews", review] => match review.parse() {
            Ok(review) => receipt::receipt(process, review)?.map(|view| serde_json::json!(view)),
            Err(_) => None,
        },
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

/// A plain answer of `status`.
fn text(status: u16, message: &str) -> Answered {
    (status, "text/plain; charset=utf-8", message.into())
}

/// A JSON error answer of `status`, shaped as `page.js` reads it (`answer.error`).
fn json_error(status: u16, message: &str) -> Answered {
    let body = serde_json::json!({ "error": message }).to_string();
    (status, "application/json", body.into_bytes())
}

/// The desk `view` as a page.
fn page(view: &Desk) -> String {
    let mut body = String::new();
    let title = desk::page(&mut body, view);
    let language = view.display.language;
    format!(
        "<!doctype html><html lang={lang} data-theme={theme} data-thumbnails=\"{widths}\"><head><meta charset=utf-8>\
         <meta name=viewport content=\"width=device-width, initial-scale=1\">\
         <title>{title} · lightbox</title><link rel=stylesheet href=/page.css></head>\
         <body><main>{body}</main>{dialog}{words}<script src=/page.js></script>\
         <script src=/places.js></script><script src=/desk.js></script></body></html>",
        title = escape(&title),
        theme = view.display.theme.name(),
        widths = widths(" "),
        lang = language.tag(),
        dialog = receipt::dialog(language),
        words = words::script(language),
    )
}

/// The store's refusal, as the runtime writes one.
fn refused(refusal: Refusal) -> Answered {
    let refused = Refused::from(refusal);
    let body = serde_json::to_vec(&refused).unwrap_or_default();
    (500, "application/json", body)
}

/// The button that delivers review `review`, undelivered, again, and where
/// the script says how that went.
fn deliver_again(language: Language, review: i64) -> String {
    format!(
        "<button type=button class=deliver data-review={review}>{again}</button> \
         <output class=delivering></output>",
        again = say(language, "Deliver again"),
    )
}

/// What the desk calls `word`, an outcome, a verdict or a state as the
/// store writes it, in its hue: "Changed", "Needs change".
fn badge(language: Language, word: &str) -> String {
    badged(word, say(language, &words(word)))
}

/// `said` in the hue of `word`.
fn badged(word: &str, said: &str) -> String {
    format!("<span class=\"badge {word}\">{said}</span>")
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
    /// A store that cannot be read is the server's fault, answered as the
    /// runtime writes a refusal, never as a page or a picture.
    #[test]
    fn a_store_that_refuses_is_answered_500_with_its_refusal() {
        let process = lightbox_service::Process {
            db: Some(std::path::PathBuf::from("/")),
        };
        let (status, media, body) = super::answered(&process, "GET", "/blobs/0");
        let refusal: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!((status, media), (500, "application/json"), "{refusal}");
        assert_eq!(refusal["faults"][0]["code"], "store", "{refusal}");
    }

    /// The desk never asks in a browser dialog, on leaving either: what is
    /// written is kept as a draft (ADR 0014).
    #[test]
    fn no_script_opens_a_browser_dialog() {
        for dialog in [
            "prompt(",
            "confirm(",
            "alert(",
            "beforeunload",
            "onbeforeunload",
        ] {
            for (name, script) in [
                ("page.js", super::SCRIPT),
                ("desk.js", super::DESK),
                ("places.js", super::PLACES),
            ] {
                assert!(!script.contains(dialog), "{name} uses {dialog}");
            }
        }
    }
}
