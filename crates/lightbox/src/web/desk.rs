//! `serve`'s first page, the desk (ADR 0021; docs/design.md, Layout): the
//! list of what waits, drawn here, beside the place where web/desk.js lays
//! the chosen card's flow and picture from the view's JSON, written into
//! the page once.

use std::fmt::Write;

use lightbox_core::desk::{Desk, Desked, Laid};
use lightbox_core::view::{Inboxed, Tally};

use super::{UNSENT, escape, plural, said};

/// The desk: its title.
pub(super) fn page(out: &mut String, view: &Desk) -> String {
    let title = String::from("Waiting for you");
    let left: usize = view.desk.iter().map(|desked| desked.cards.len()).sum();
    out.push_str(
        "<div class=desk><nav class=list aria-label=\"What waits\"><header>\
         <p><b>lightbox</b> · <a href=/projects>every project</a></p><h1>Waiting for you</h1>",
    );
    if view.inbox.inbox.is_empty() {
        out.push_str("</header>");
        out.push_str(UNSENT);
        out.push_str(
            "<p>Nothing waits for you: every picture's latest version, and every text item, has your verdict.</p>\
             </nav></div>",
        );
        return title;
    }
    let _ = write!(
        out,
        "<p class=left data-cards={left}>{}</p></header>{UNSENT}",
        left_said(left)
    );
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

/// How many cards are left, in words.
fn left_said(left: usize) -> String {
    format!("{} left", plural(left, "card"))
}

/// A project in the list: its short name, linked to its inbox page, what
/// waits there beside its cards, then its cards.
fn project(out: &mut String, row: &Inboxed, desked: &Desked) {
    let _ = write!(
        out,
        "<section class=project><h2><a href={page} title=\"{origin}\">{name}</a></h2>",
        page = escape(&row.page),
        origin = escape(&row.project.project),
        name = escape(&desked.name),
    );
    let mut also = Vec::new();
    if !row.awaited.is_empty() {
        also.push(String::from("an agent waits"));
    }
    if row.pending.text > 0 {
        also.push(plural(row.pending.text as usize, "text item"));
    }
    if row.clashes > 0 {
        let one = if row.clashes == 1 { "clash" } else { "clashes" };
        also.push(format!("{} {one}", row.clashes));
    }
    if !also.is_empty() {
        let _ = write!(
            out,
            "<p class=also><a href={page}>{also}, on its page</a></p>",
            page = escape(&row.page),
            also = escape(&capital(&also.join(", "))),
        );
    }
    if !desked.cards.is_empty() {
        out.push_str("<ol>");
        for card in &desked.cards {
            listed(out, desked.project, card);
        }
        out.push_str("</ol>");
    }
    out.push_str("</section>");
}

/// `text` with its first letter upper case.
fn capital(text: &str) -> String {
    let mut characters = text.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().chain(characters).collect(),
        None => String::new(),
    }
}

/// A card in the list: the crop that tells it apart, its name and its
/// counts, linked to its place on the desk.
fn listed(out: &mut String, project: i64, card: &Laid) {
    let key = escape(&card.key);
    let _ = write!(
        out,
        "<li><a class=listed href=\"/?project={project}&amp;card={address}\" data-project={project} data-key=\"{key}\">\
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
