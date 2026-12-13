//! The desk supplies a language and a submitted review's receipt.
//! [`dialog`] draws the empty dialog over the desk. [`drawn`] fills it with
//! where the review went, everything the agent reads, and the folded issue
//! or comment. Both render from their arguments alone.

use std::fmt::Write;

use lightbox_core::display::Language;
use lightbox_core::view::{Receipt, ReceiptImage, batch_page};
use lightbox_core::{Delivery, Geometry, State, Verdict};

use super::{badge, badged, deliver_again, escape, fill, say, time};

/// The dialog the script shows receipts in.
pub(super) fn dialog(language: Language) -> String {
    format!(
        "<dialog class=receipts aria-labelledby=receipts-title>\
         <header><h2 id=receipts-title>{title}</h2>\
         <form method=dialog><button>{close}</button></form></header><div class=body></div></dialog>",
        title = say(language, "What you submitted"),
        close = say(language, "Close"),
    )
}

/// The receipt `view`, drawn in `language`.
pub(super) fn drawn(view: &Receipt, language: Language) -> String {
    let say = |text| say(language, text);
    let mut receipt = String::new();
    let out = &mut receipt;
    let review = &view.review;
    let state = review.delivery.parts().0;
    let _ = write!(out, "<article class=\"receipt {state}\">");
    match &review.delivery {
        Delivery::Delivered {
            issue: Some(issue), ..
        } => {
            let (went, title) = match &view.filed {
                Some(filed) => (say("Filed as a new issue"), filed.title.as_str()),
                None => (say("Joined to an issue"), say("being worked on")),
            };
            let _ = write!(
                out,
                "<p class=went>{went}</p>\
                 <h3><b class=issue>{issue}</b> {title}</h3>",
                went = badged("delivered", went),
                issue = escape(issue),
                title = escape(title),
            );
        }
        Delivery::Delivered { .. } => {
            let _ = write!(
                out,
                "<p class=went>{went}</p><h3>{by}</h3>",
                went = badged("delivered", say("The agent has it")),
                by = say("Taken by the agent that was waiting for this review"),
            );
        }
        Delivery::Undelivered { reason } => {
            let _ = write!(
                out,
                "<p class=went>{went} {none}</p>\
                 <p class=reason>{reason}</p><p>{again}</p>",
                went = badged("undelivered", say("Not delivered")),
                none = say("No agent has this review yet."),
                reason = escape(reason),
                again = deliver_again(language, review.id),
            );
        }
        Delivery::NothingToActOn => {
            let _ = write!(
                out,
                "<p class=went>{went} {why}</p>",
                went = badged("nothing_to_act_on", say("Nothing to act on")),
                why = say("It only passes: no issue is filed."),
            );
        }
        Delivery::Pending => {
            let _ = write!(
                out,
                "<p class=went>{}</p>",
                badged("undelivered", say("Not delivered yet"))
            );
        }
    }
    let (id, time) = (review.id.to_string(), time(review.submitted_at));
    let of = match view.batch {
        Some(batch) => {
            let said = fill(language, "batch #{batch}", &[("batch", &batch.to_string())]);
            let batch = format!("<a href=\"{}\">{said}</a>", batch_page(batch));
            let holds = [("id", id.as_str()), ("batch", &batch), ("time", &time)];
            fill(language, "Review #{id} of {batch}, {time}", &holds)
        }
        None => fill(
            language,
            "Review #{id}, {time}",
            &[("id", &id), ("time", &time)],
        ),
    };
    let _ = write!(out, "<p class=quiet>{of}</p>");
    if !review.summary.trim().is_empty() {
        let _ = write!(
            out,
            "<div class=summary><p class=words>{summary}</p>{progress}</div>",
            summary = escape(&review.summary),
            progress = progress(language, view.summary_state, view.summary_note.as_deref()),
        );
    }
    for image in &view.images {
        pictured(out, language, image);
    }
    for text in &view.texts {
        let _ = write!(
            out,
            "<section><h4>{title} {verdict}</h4>\
             <p class=words>{note}</p>{progress}</section>",
            title = escape(&text.title),
            verdict = badge(language, text.verdict.as_str()),
            note = escape(&text.note),
            progress = progress(language, text.state, text.done_note.as_deref()),
        );
    }
    let issue = view.filed.as_ref().map(|filed| &filed.body);
    for (named, text) in [
        (say("The issue's text"), issue),
        (say("The comment's text"), view.comment.as_ref()),
    ] {
        if let Some(text) = text {
            let _ = write!(
                out,
                "<details><summary>{named}</summary><div class=filed>{text}</div></details>",
                text = escape(text)
            );
        }
    }
    out.push_str("</article>");
    receipt
}

/// A version in the receipt: its name and verdict, and each comment beside
/// a crop around its mark; with no comment, the whole picture.
fn pictured(out: &mut String, language: Language, image: &ReceiptImage) {
    let _ = write!(
        out,
        "<section><h4>{title} v{seq} {verdict}</h4><p class=path>{path}</p>",
        seq = image.version,
        title = escape(&image.title),
        path = escape(&image.path),
        verdict = verdict(language, image.verdict),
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
                progress = progress(language, comment.state, comment.note.as_deref()),
            );
        }
        out.push_str("</ol>");
    }
    out.push_str("</section>");
}

/// A verdict a review gave, as a badge, "Passed" as the desk says it;
/// nothing for none.
fn verdict(language: Language, verdict: Option<Verdict>) -> String {
    match verdict {
        Some(Verdict::Pass) => format!("{} ", badged("pass", say(language, "Passed"))),
        Some(verdict) => format!("{} ", badge(language, verdict.as_str())),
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
fn progress(language: Language, state: State, note: Option<&str>) -> String {
    let note = match note {
        Some(note) => format!(
            " <span class=note>{}</span>",
            fill(language, "Agent: {note}", &[("note", &escape(note))])
        ),
        None => String::new(),
    };
    format!(
        "<p class=progress>{}{note}</p>",
        badge(language, state.as_str())
    )
}

#[cfg(test)]
#[test]
fn pending_receipt_shows_a_localized_badge_without_offering_a_retry() {
    let view = Receipt {
        review: lightbox_core::view::ReviewRow {
            id: 1,
            summary: String::new(),
            submitted_at: 0,
            delivery: Delivery::Pending,
        },
        batch: None,
        summary_state: State::Unread,
        summary_note: None,
        filed: None,
        comment: None,
        images: vec![],
        texts: vec![],
    };
    let page = drawn(&view, Language::Zh);
    assert!(page.contains("class=\"badge undelivered\">尚未送达<"));
    assert!(!page.contains("class=deliver "));
}
