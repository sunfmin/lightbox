//! `serve`'s first page, the desk (ADR 0021; docs/design.md, Layout): the
//! open project's list, drawn here, beside the place where web/desk.js lays
//! the chosen card's flow and picture, the text items or the clashes from
//! the view's JSON, written into the page once.

use std::fmt::Write;

use lightbox_core::alignment::{Group, LOOK};
use lightbox_core::card::words;
use lightbox_core::deleted::Count;
use lightbox_core::desk::{Desk, Desked, Laid, News, Switched};
use lightbox_core::display::{Appearance, Display, Width};
use lightbox_core::view::inbox_page;

use super::{HOME, escape, picker, plural, submitted, time};

/// The page at an address that names no project: it leads to where the
/// person was in the project last open in their browser, else to the
/// switcher's first, which the desk opens for a project it does not know.
pub(super) const ENTER: &str = "<!doctype html><html lang=en><head><meta charset=utf-8><title>lightbox</title>\
     <script src=/places.js></script>\
     <script>location.replace(places.last() ?? \"/?project=first\")</script></head>\
     <body><a href=\"/?project=first\">The desk</a></body></html>";

/// The desk: its title, the open project's name.
pub(super) fn page(out: &mut String, view: &Desk) -> String {
    out.push_str("<div class=desk><nav class=list aria-label=\"The project\">");
    let open = (view.open.as_ref()).and_then(|open| {
        let one = |one: &&Switched| one.project.id == open.project;
        Some((view.projects.iter().find(one)?, open))
    });
    if let Some((shown, desked)) = open {
        switcher(out, shown, &view.projects);
        project(out, desked);
    } else {
        out.push_str(
            "<p>No pictures yet: <code>lightbox add &lt;dir&gt;</code>, run in a repo, records a render's.</p>",
        );
    }
    let _ = write!(
        out,
        "<footer>{HOME}</footer></nav><section class=work aria-label=\"The card\" data-look={LOOK}><div class=switches>"
    );
    switches(out, view.display);
    picker(out, &view.languages);
    out.push_str("</div></section></div>");
    let json = serde_json::to_string(view).unwrap_or_default();
    // In a script element only `</` ends it early.
    let _ = write!(
        out,
        "<script type=application/json id=laid>{}</script>",
        json.replace("</", "<\\/")
    );
    open.map_or_else(|| String::from("The desk"), |(shown, _)| shown.name.clone())
}

/// The switcher over the list: the project open, `shown`, as the button
/// that opens it, marked when another has something new; then a field to
/// find one by name, and `projects`, each with what is new in it.
fn switcher(out: &mut String, shown: &Switched, projects: &[Switched]) {
    let others = |one: &Switched| one.project.id != shown.project.id && one.news.any();
    let mark = if projects.iter().any(others) {
        "<span class=elsewhere role=img aria-label=\"Another project has something new\" \
         title=\"Another project has something new\"></span>"
    } else {
        ""
    };
    let _ = write!(
        out,
        "<div class=switcher><button type=button class=which aria-expanded=false aria-controls=projects title=\"{origin}\">\
         <b>{name}</b>{mark}<kbd>G</kbd></button><div id=projects hidden>\
         <input type=search placeholder=\"Find a project\" aria-label=\"Find a project\" autocomplete=off><ul>",
        origin = escape(&shown.project.project),
        name = escape(&shown.name),
    );
    for one in projects {
        let (current, tick) = if one.project.id == shown.project.id {
            (" aria-current=true", "✓")
        } else {
            ("", "")
        };
        let (class, news) = match news(&one.news) {
            news if news.is_empty() => ("quiet", String::from("Nothing new")),
            news => ("news", news),
        };
        let _ = write!(
            out,
            "<li><a href=\"{page}\" title=\"{origin}\"{current}><span class=tick aria-hidden=true>{tick}</span>\
             <b>{name}</b><span class={class}>{news}</span></a></li>",
            page = inbox_page(one.project.id),
            origin = escape(&one.project.project),
            name = escape(&one.name),
        );
    }
    out.push_str("</ul><p class=quiet hidden>No project is called that.</p></div></div>");
}

/// What is new in a project, in words: "An agent waits · 2 text items";
/// empty for nothing.
fn news(news: &News) -> String {
    let mut said = Vec::new();
    match news.awaited {
        0 => {}
        1 => said.push(String::from("An agent waits")),
        more => said.push(format!("{more} agents wait")),
    }
    if news.texts > 0 {
        said.push(plural(news.texts as usize, "text item"));
    }
    for (count, what) in [(news.acted, "acted on"), (news.changed, "changed")] {
        if count > 0 {
            said.push(format!("{count} {what}"));
        }
    }
    said.join(" · ")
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

/// The open project's list, from its top: the reviews agents wait on, each
/// leading to its batch; those not delivered; the row of its text items,
/// those judged folded under it; its cards by group, each under its name with
/// its dot and count, those aligned folded; what is deleted, folded; and the
/// clashes, one row, folded. What was judged and what is deleted the script
/// reads once unfolded.
fn project(out: &mut String, desked: &Desked) {
    let id = desked.project;
    for awaited in &desked.awaited {
        let _ = write!(
            out,
            "<p class=awaited data-review={review}><a href=/batches/{batch}><b class=\"badge awaited\">An agent waits</b> \
             for your review of batch #{batch}, since {since}</a></p>",
            review = awaited.review,
            batch = awaited.batch,
            since = time(awaited.since),
        );
    }
    submitted(out, "Reviews not delivered", &desked.undelivered);
    if !desked.texts.is_empty() || desked.judged > 0 {
        let said = ("texts", "Text to agree on", "What agents expect");
        row(out, id, desked.texts.len(), said);
    }
    if desked.judged > 0 {
        let _ = write!(
            out,
            "<details class=judged data-opens=/api/projects/{id}/judged>\
             <summary>Judged <span class=quiet>{}</span></summary><ol></ol></details>",
            desked.judged
        );
    }
    for group in Group::ALL {
        let cards = || desked.cards.iter().filter(|card| card.group == group);
        let count = cards().count();
        if count == 0 {
            continue;
        }
        let (dot, name) = group.said();
        let named = format!(
            "<span class=\"dot {dot}\" aria-hidden=true></span> {name} <span class=quiet>{count}</span>"
        );
        let (open, close) = match group {
            Group::Aligned => (
                format!("<details class=group><summary>{named}</summary>"),
                "</details>",
            ),
            _ => (
                format!("<section class=group><h2>{named}</h2>"),
                "</section>",
            ),
        };
        out.push_str(&open);
        out.push_str("<ol>");
        for card in cards() {
            listed(out, id, card);
        }
        out.push_str("</ol>");
        out.push_str(close);
    }
    if desked.deleted != Count::default() {
        let _ = write!(
            out,
            "<details class=\"group gone\" data-opens=/api/projects/{id}/deleted>\
             <summary>Deleted <span class=quiet>{}</span></summary><ol></ol></details>",
            counted(desked.deleted)
        );
    }
    let clashes = desked.clashes.len();
    if clashes > 0 {
        let _ = write!(
            out,
            "<details class=group><summary>Clashes <span class=quiet>{clashes}</span></summary>"
        );
        let said = ("clashes", "Two pictures at one path", "For an agent to fix");
        row(out, id, clashes, said);
        out.push_str("</details>");
    }
}

/// How much is deleted, in words, what it has none of left out: "1 flow, 12
/// pictures".
fn counted(Count { flows, pictures }: Count) -> String {
    let said: Vec<String> = [(flows, "flow"), (pictures, "picture")]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, one)| plural(count, one))
        .collect();
    said.join(", ")
}

/// The row of `count` things of project `id` that are no card, opened at
/// `key`, called `name`, and `what` they are.
fn row(out: &mut String, id: i64, count: usize, (key, name, what): (&str, &str, &str)) {
    let _ = write!(
        out,
        "<ol><li><a class=listed href=\"/?project={id}&amp;card={key}\"><span class=\"told many\">{count}</span>\
         <span class=words><b class=name>{name}</b><span class=counts>{what}</span></span>\
         <span class=tick aria-hidden=true></span></a></li></ol>",
    );
}

/// A card in the list: the crop that tells it apart and its name, linked to
/// its place on the desk; the script says how its steps stand.
fn listed(out: &mut String, project: i64, card: &Laid) {
    let _ = write!(
        out,
        "<li><a class=listed href=\"/?project={project}&amp;card={address}\">\
         {crop}<span class=words><b class=name>{name}</b><span class=counts></span><span class=pips></span></span></a></li>",
        address = escape(&encoded(&card.key)),
        crop = crop(card),
        name = escape(&card.name),
    );
}

/// The crop of the picture that put `card` in its group
/// ([`lightbox_core::desk::group`]): around its change, the box outlined;
/// else its top. The script draws it in its place.
fn crop(card: &Laid) -> String {
    let Some(told) = card.telling else {
        return String::from("<span class=\"told none\"></span>");
    };
    let Some(pic) = (card.steps.get(told.step))
        .and_then(|step| step.states.get(told.state))
        .and_then(|state| state.pictures.get(told.picture))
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
