//! `serve`'s first page, the desk (ADR 0021; docs/design.md, Layout): the
//! list of what waits, drawn here, beside the place where web/desk.js lays
//! the chosen card's flow and picture, the text items or the clashes from
//! the view's JSON, written into the page once.

use std::fmt::Write;

use lightbox_core::card::words;
use lightbox_core::desk::{Desk, Desked, Laid};
use lightbox_core::display::{Appearance, Display, Width};
use lightbox_core::view::{Inboxed, Tally};

use super::{HOME, deleted, escape, picker, plural, said, time};

/// The desk: its title.
pub(super) fn page(out: &mut String, view: &Desk) -> String {
    let title = String::from("Waiting for you");
    let left = (view.desk.iter())
        .flat_map(|desked| &desked.cards)
        .filter(|card| card.tally.waits())
        .count();
    out.push_str("<div class=desk><nav class=list aria-label=\"What waits\"><header><p>");
    out.push_str(HOME);
    out.push_str("</p><h1>Waiting for you</h1>");
    // Nothing waiting, the page is still the desk: a draft not sent is
    // gathered beside it.
    if view.inbox.inbox.is_empty() {
        out.push_str(
            "</header><p>Nothing waits for you: every picture's latest version, and every text item, has your verdict.</p>",
        );
    } else {
        let _ = write!(
            out,
            "<p class=left data-cards={left}>{}</p></header>",
            left_said(left)
        );
    }
    switches(out, view.display);
    picker(out, &view.languages);
    for (row, desked) in view.inbox.inbox.iter().zip(&view.desk) {
        project(out, row, desked);
    }
    out.push_str("</nav><section class=work aria-label=\"The card\"></section></div>");
    let json = serde_json::to_string(view).unwrap_or_default();
    // In a script element only `</` ends it early.
    let _ = write!(
        out,
        "<script type=application/json id=laid>{}</script>",
        json.replace("</", "<\\/")
    );
    title
}

/// The width and the appearance shown of every picture (ADR 0025), each a
/// switch between its two, for the script to post.
fn switches(out: &mut String, shown: Display) {
    let widths = Width::ALL.map(|width| (width.name(), width == shown.width));
    let appearances = Appearance::ALL.map(|one| (one.name(), one == shown.appearance));
    out.push_str("<div class=display>");
    for (dimension, values) in [("width", widths), ("appearance", appearances)] {
        let _ = write!(
            out,
            "<span role=group aria-label=\"The pictures' {dimension}\">"
        );
        for (value, pressed) in values {
            let _ = write!(
                out,
                "<button type=button name={dimension} value={value} aria-pressed={pressed}>{said}</button>",
                said = words(value),
            );
        }
        out.push_str("</span>");
    }
    out.push_str("<output></output></div>");
}

/// How many cards are left, in words.
fn left_said(left: usize) -> String {
    format!("{} left", plural(left, "card"))
}

/// A project in the list: its short name, linked to its page; the reviews
/// agents wait on, each leading to its batch; its cards; then one row for
/// its text items and one for its clashes, however many there are.
fn project(out: &mut String, row: &Inboxed, desked: &Desked) {
    let id = desked.project;
    let _ = write!(
        out,
        "<section class=project data-project={id}><h2><a href=/projects/{id} title=\"{origin}\">{name}</a></h2>",
        origin = escape(&row.project.project),
        name = escape(&desked.name),
    );
    for awaited in &row.awaited {
        let _ = write!(
            out,
            "<p class=awaited data-review={review}><a href=/batches/{batch}><b class=\"badge awaited\">An agent waits</b> \
             for your review of batch #{batch}, since {since}</a></p>",
            review = awaited.review,
            batch = awaited.batch,
            since = time(awaited.since),
        );
    }
    out.push_str("<ol>");
    for card in &desked.cards {
        listed(out, id, card);
    }
    let texts = ("texts", "Text to agree on", "What agents expect");
    let clashes = ("clashes", "Clashes", "Two pictures at one path");
    for ((key, name, what), count) in [(texts, desked.texts.len()), (clashes, desked.clashes.len())]
    {
        if count > 0 {
            let _ = write!(
                out,
                "<li><a class=listed href=\"/?project={id}&amp;card={key}\"><span class=\"told many\">{count}</span>\
                 <span class=words><b class=name>{name}</b><span class=counts>{what}</span></span>\
                 <span class=tick aria-hidden=true></span></a></li>",
            );
        }
    }
    out.push_str("</ol>");
    out.push_str(&deleted::link(
        &row.project,
        desked.deleted,
        "<p class=also>",
    ));
    out.push_str("</section>");
}

/// A card in the list: the crop that tells it apart, its name and its
/// counts, linked to its place on the desk.
fn listed(out: &mut String, project: i64, card: &Laid) {
    let _ = write!(
        out,
        "<li><a class=listed href=\"/?project={project}&amp;card={address}\">\
         {crop}<span class=words><b class=name>{name}</b><span class=counts>{counts}</span></span>\
         <span class=tick aria-hidden=true></span></a></li>",
        address = escape(&encoded(&card.key)),
        crop = crop(card),
        name = escape(&card.name),
        counts = counts(&card.tally),
    );
}

/// The crop that tells `card` apart ([`lightbox_core::desk::telling`]):
/// around its largest change, the box outlined; else its cover's top. The
/// script draws it in its place.
fn crop(card: &Laid) -> String {
    let Some(told) = card.telling else {
        return String::from("<span class=\"told none\"></span>");
    };
    let Some(pic) = (card.steps.get(told.step))
        .and_then(|step| step.states.get(told.state))
        .and_then(|state| state.pictures.first())
    else {
        return String::from("<span class=\"told none\"></span>");
    };
    let (width, height) = (pic.version.width, pic.version.height);
    let (class, (x, y, across, down)) = match told.area {
        Some(area) => ("told", (area.x, area.y, area.width, area.height)),
        // The top, as wide as the crop shows it whole.
        None => ("told whole", (0, 0, width / 8 * 5, width / 32 * 15)),
    };
    format!(
        "<span class=\"{class}\"><span class=crop data-sha256={sha} data-width={width} data-height={height} \
         data-geometry=\"{{&quot;shape&quot;:&quot;region&quot;,&quot;x&quot;:{x},&quot;y&quot;:{y},\
         &quot;width&quot;:{across},&quot;height&quot;:{down}}}\"></span></span>",
        sha = pic.version.sha256,
    )
}

/// How many of a card's states wait, in words: "2 changed, 1 new".
fn counts(tally: &Tally) -> String {
    said(
        &[(tally.changed, "changed"), (tally.new, "new")],
        "none waiting",
    )
}

/// `text` as a query's value: each byte but a letter, a digit and `-_.~`
/// percent-encoded.
fn encoded(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}
