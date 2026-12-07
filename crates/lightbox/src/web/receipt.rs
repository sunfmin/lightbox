//! A submitted review's receipt as HTML: where it went, then everything the
//! agent reads of it, then the issue's body, folded. The page of
//! `/reviews/<id>` holds it, and the script lays it in a dialog over
//! the page it was submitted or opened on.

use std::fmt::Write;

use lightbox_core::view::{Receipt, ReceiptImage};
use lightbox_core::{Delivery, Geometry, State};

use super::{deliver_again, escape, nav, time, verdict};

/// The dialog the script shows receipts in: what it holds is read from
/// each review's own page.
pub const DIALOG: &str = "<dialog class=receipts aria-labelledby=receipts-title>\
                          <header><h2 id=receipts-title>What you submitted</h2>\
                          <form method=dialog><button>Close</button></form></header><div class=body></div></dialog>";

/// A review's page: its receipt alone; its title.
pub fn page(out: &mut String, view: &Receipt) -> String {
    let title = format!("review #{}", view.review.id);
    nav(out, None, &[(&title, None)]);
    out.push_str("<h1>What you submitted</h1>");
    receipt(out, view);
    title
}

/// The receipt itself.
fn receipt(out: &mut String, view: &Receipt) {
    let review = &view.review;
    let state = review.delivery.parts().0;
    let _ = write!(out, "<article class=\"receipt {state}\">");
    match (&review.delivery, &view.filed) {
        (Delivery::Delivered { issue: Some(issue) }, Some(filed)) => {
            let _ = write!(
                out,
                "<p class=went><span class=\"badge delivered\">Filed as an issue</span></p>\
                 <h3><b class=issue>{issue}</b> {title}</h3>",
                issue = escape(issue),
                title = escape(&filed.title),
            );
        }
        (Delivery::Delivered { .. }, _) => out.push_str(
            "<p class=went><span class=\"badge delivered\">The agent has it</span></p>\
             <h3>Taken by the agent that was waiting for this review</h3>",
        ),
        (Delivery::Undelivered { reason }, _) => {
            let _ = write!(
                out,
                "<p class=went><span class=\"badge undelivered\">Not delivered</span> No agent has this review yet.</p>\
                 <p class=reason>{reason}</p><p>{again}</p>",
                reason = escape(reason),
                again = deliver_again(review.id),
            );
        }
        (Delivery::NothingToActOn, _) => out.push_str(
            "<p class=went><span class=\"badge nothing_to_act_on\">Nothing to act on</span> It only passes: no issue is filed.</p>",
        ),
        (Delivery::Pending, _) => out.push_str(
            "<p class=went><span class=\"badge undelivered\">Not delivered yet</span></p>",
        ),
    }
    let of = match view.batch {
        Some(batch) => format!(" of <a href=/batches/{batch}>batch #{batch}</a>"),
        None => String::new(),
    };
    let _ = write!(
        out,
        "<p class=quiet>Review #{id}{of}, {time}</p>",
        id = review.id,
        time = time(review.submitted_at),
    );
    if !review.summary.trim().is_empty() {
        let _ = write!(
            out,
            "<div class=summary><p class=words>{summary}</p>{progress}</div>",
            summary = escape(&review.summary),
            progress = progress(view.summary_state, view.summary_note.as_deref()),
        );
    }
    for image in &view.images {
        pictured(out, image);
    }
    for text in &view.texts {
        let _ = write!(
            out,
            "<section><h4>{title} <span class=\"badge {verdict}\">{verdict}</span></h4>\
             <p class=words>{note}</p>{progress}</section>",
            title = escape(&text.title),
            verdict = text.verdict.as_str(),
            note = escape(&text.note),
            progress = progress(text.state, text.done_note.as_deref()),
        );
    }
    if let Some(filed) = &view.filed {
        let _ = write!(
            out,
            "<details><summary>The issue's text</summary><div class=filed>{}</div></details>",
            escape(&filed.body)
        );
    }
    out.push_str("</article>");
}

/// A version in the receipt: its name and verdict, and each comment beside
/// a crop around its mark; with no comment, the whole picture.
fn pictured(out: &mut String, image: &ReceiptImage) {
    let _ = write!(
        out,
        "<section><h4><a class=path href=/images/{id}/versions/{seq}>{path} v{seq}</a>{verdict}</h4>",
        id = image.image,
        seq = image.version,
        path = escape(&image.path),
        verdict = verdict(image.verdict),
    );
    if image.comments.is_empty() {
        out.push_str(&crop(image, None));
    } else {
        out.push_str("<ol>");
        for comment in &image.comments {
            let _ = write!(
                out,
                "<li class=record>{crop}<div><p class=words>{text}</p>{progress}</div></li>",
                crop = crop(image, Some(comment.geometry)),
                text = escape(&comment.text),
                progress = progress(comment.state, comment.note.as_deref()),
            );
        }
        out.push_str("</ol>");
    }
    out.push_str("</section>");
}

/// Where the script draws the crop of `image`'s picture around `geometry`,
/// the mark on it; with none, the whole picture.
fn crop(image: &ReceiptImage, geometry: Option<Geometry>) -> String {
    let geometry = geometry
        .and_then(|geometry| serde_json::to_string(&geometry).ok())
        .map(|geometry| format!(" data-geometry=\"{}\"", escape(&geometry)))
        .unwrap_or_default();
    format!(
        "<span class=crop data-sha256={sha} data-width={width} data-height={height}{geometry}></span>",
        sha = image.sha256,
        width = image.width,
        height = image.height,
    )
}

/// How far the agent is with a comment, a summary or a text verdict, and
/// its note.
fn progress(state: State, note: Option<&str>) -> String {
    let state = state.as_str();
    let note = match note {
        Some(note) => format!(" <span class=note>Agent: {}</span>", escape(note)),
        None => String::new(),
    };
    format!("<p class=progress><span class=\"badge {state}\">{state}</span>{note}</p>")
}
