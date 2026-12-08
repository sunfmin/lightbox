//! A submitted review's receipt as HTML: where it went, then everything the
//! agent reads of it, then the issue's body, folded. The script reads it at
//! `/receipts/<id>`, and lays it in a dialog over the desk.

use std::fmt::Write;

use lightbox_core::view::{Receipt, ReceiptImage, batch_page};
use lightbox_core::{Delivery, Geometry, State, Verdict};
pub use lightbox_service::receipt::receipt;

use super::{badge, deliver_again, escape, time};

/// The dialog the script shows receipts in.
pub const DIALOG: &str = "<dialog class=receipts aria-labelledby=receipts-title>\
                          <header><h2 id=receipts-title>What you submitted</h2>\
                          <form method=dialog><button>Close</button></form></header><div class=body></div></dialog>";

/// The receipt `view`, drawn.
pub fn drawn(view: &Receipt) -> String {
    let mut receipt = String::new();
    let out = &mut receipt;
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
        Some(batch) => format!(" of <a href=\"{}\">batch #{batch}</a>", batch_page(batch)),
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
            "<section><h4>{title} {verdict}</h4>\
             <p class=words>{note}</p>{progress}</section>",
            title = escape(&text.title),
            verdict = badge(text.verdict.as_str()),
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
    receipt
}

/// A version in the receipt: its name and verdict, and each comment beside
/// a crop around its mark; with no comment, the whole picture.
fn pictured(out: &mut String, image: &ReceiptImage) {
    let _ = write!(
        out,
        "<section><h4>{title} v{seq} {verdict}</h4><p class=path>{path}</p>",
        seq = image.version,
        title = escape(&image.title),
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

/// A verdict a review gave, as a badge, "Passed" as the desk says it;
/// nothing for none.
fn verdict(verdict: Option<Verdict>) -> String {
    match verdict {
        Some(Verdict::Pass) => String::from("<span class=\"badge pass\">Passed</span> "),
        Some(verdict) => format!("{} ", badge(verdict.as_str())),
        None => String::new(),
    }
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
    let note = match note {
        Some(note) => format!(" <span class=note>Agent: {}</span>", escape(note)),
        None => String::new(),
    };
    format!("<p class=progress>{}{note}</p>", badge(state.as_str()))
}
