//! `serve`'s one page, the desk (ADR 0021; docs/design.md, Layout): the
//! open project's list, drawn here, beside the place where web/desk.js lays
//! the chosen card's flow and picture, the text items or the clashes from
//! the view's JSON, written into the page once.

use std::fmt::Write;

use lightbox_core::Languages;
use lightbox_core::alignment::{Group, LOOK};
use lightbox_core::card::words;
use lightbox_core::deleted::Count;
use lightbox_core::desk::{Batched, Desk, Desked, Laid, News, ROOT, Switched};
use lightbox_core::display::{Appearance, Display, Language, Width};
use lightbox_core::view::{ReviewRow, batch_page, inbox_page};

use super::words::plural;
use super::{badge, deliver_again, escape, fill, say, time};

/// The page at an address that names no project: it leads to where the
/// person was in the project last open in their browser, else to the
/// switcher's first, which the desk opens for a project it does not know.
pub(super) const ENTER: &str = "<!doctype html><html lang=en><head><meta charset=utf-8><title>lightbox</title>\
     <script src=/places.js></script>\
     <script>location.replace(places.last() ?? \"/?project=first\")</script></head>\
     <body><a href=\"/?project=first\">The desk</a></body></html>";

/// The desk: its title, the open project's name.
pub(super) fn page(out: &mut String, view: &Desk) -> String {
    let language = view.display.language;
    let _ = write!(
        out,
        "<div class=desk><nav class=list aria-label=\"{}\">",
        say(language, "The project")
    );
    let open = (view.open.as_ref()).and_then(|open| {
        let one = |one: &&Switched| one.project.id == open.project;
        Some((view.projects.iter().find(one)?, open))
    });
    if let Some((shown, desked)) = open {
        switcher(out, view.display, shown, &view.projects);
        match &desked.batch {
            Some(batch) => batched(out, language, desked, batch),
            None => project(out, language, desked),
        }
    } else {
        let command = "<code>lightbox add &lt;dir&gt;</code>";
        let none = fill(
            language,
            "No pictures yet: {command}, run in a repo, records a render's.",
            &[("command", command)],
        );
        let _ = write!(out, "<p>{none}</p>");
    }
    let _ = write!(
        out,
        "</nav><section class=work aria-label=\"{}\" data-look={LOOK}>",
        say(language, "The card")
    );
    if let Some((desked, batch)) =
        open.and_then(|(_, desked)| Some((desked, desked.batch.as_ref()?)))
    {
        asks(out, language, desked.project, batch);
    }
    out.push_str("<div class=switches>");
    switches(out, view.display);
    picker(out, language, &view.languages);
    out.push_str("</div></section></div>");
    let json = serde_json::to_string(view).unwrap_or_default();
    // Escape `<` so neither `</script>` nor `<!--` + `<script>` breaks script parsing.
    let _ = write!(
        out,
        "<script type=application/json id=laid>{}</script>",
        json.replace('<', "\\u003c")
    );
    open.map_or_else(
        || say(language, "The desk").to_owned(),
        |(shown, _)| shown.name.clone(),
    )
}

/// The switcher over the list: the project open, `shown`, as the button
/// that opens it, marked when another has something new; then a field to
/// find one by name, and `projects`, each with what is new in it. Beside the
/// name, the buttons of the desk's own language (ADR 0031), by the name of the
/// one it turns to, and theme (ADR 0030): the script says which that turns to,
/// since only the browser knows the system's.
fn switcher(out: &mut String, display: Display, shown: &Switched, projects: &[Switched]) {
    let language = display.language;
    let other = language.other();
    let others = |one: &Switched| one.project.id != shown.project.id && one.news.any();
    let mark = if projects.iter().any(others) {
        let said = say(language, "Another project has something new");
        format!("<span class=elsewhere role=img aria-label=\"{said}\" title=\"{said}\"></span>")
    } else {
        String::new()
    };
    let _ = write!(
        out,
        "<div class=switcher><button type=button class=which aria-expanded=false aria-controls=projects title=\"{origin}\">\
         <b>{name}</b>{mark}<kbd>G</kbd></button>\
         <button type=button class=language value={value} lang={tag}>{itself}</button>\
         <button type=button class=theme></button><output></output>\
         <div id=projects hidden>\
         <input type=search placeholder=\"{find}\" aria-label=\"{find}\" autocomplete=off><ul>",
        origin = escape(&shown.project.project),
        name = escape(&shown.name),
        find = say(language, "Find a project"),
        value = other.name(),
        tag = other.tag(),
        itself = other.itself(),
    );
    for one in projects {
        let (current, tick) = if one.project.id == shown.project.id {
            (" aria-current=true", "✓")
        } else {
            ("", "")
        };
        let (class, news) = match news(language, &one.news) {
            news if news.is_empty() => ("quiet", say(language, "Nothing new").to_owned()),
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
    let none = say(language, "No project is called that.");
    let _ = write!(out, "</ul><p class=quiet hidden>{none}</p></div></div>");
}

/// What is new in a project, in words: "An agent waits · 2 text items";
/// empty for nothing.
fn news(language: Language, news: &News) -> String {
    let mut said = Vec::new();
    match news.awaited {
        0 => {}
        1 => said.push(say(language, "An agent waits").to_owned()),
        more => said.push(fill(
            language,
            "{count} agents wait",
            &[("count", &more.to_string())],
        )),
    }
    if news.texts > 0 {
        said.push(plural(language, news.texts as usize, "text item"));
    }
    if news.acted > 0 {
        let count = news.acted.to_string();
        said.push(fill(language, "{count} acted on", &[("count", &count)]));
    }
    if news.changed > 0 {
        let count = news.changed.to_string();
        said.push(fill(language, "{count} changed", &[("count", &count)]));
    }
    said.join(" · ")
}

/// The width and the appearance shown of every picture (ADR 0025), each a
/// switch between its two, for the script to post.
fn switches(out: &mut String, shown: Display) {
    let language = shown.language;
    let widths = Width::ALL.map(|width| (width.name(), width == shown.width));
    let appearances = Appearance::ALL.map(|one| (one.name(), one == shown.appearance));
    out.push_str("<div class=display>");
    for (dimension, of, values) in [
        ("width", say(language, "The pictures' width"), widths),
        (
            "appearance",
            say(language, "The pictures' appearance"),
            appearances,
        ),
    ] {
        let _ = write!(out, "<span role=group aria-label=\"{of}\">");
        for (value, pressed) in values {
            let _ = write!(
                out,
                "<button type=button name={dimension} value={value} aria-pressed={pressed}>{said}</button>",
                said = say(language, &words(value)),
            );
        }
        out.push_str("</span>");
    }
    out.push_str("<output></output></div>");
}

/// The languages the page shows, closed until pressed: those to choose
/// from, for the script to post; nothing when there is none.
fn picker(out: &mut String, language: Language, languages: &Languages) {
    if languages.is_empty() {
        return;
    }
    let shown = match languages.chosen.as_slice() {
        [] => say(language, "all").to_owned(),
        chosen => escape(&chosen.join(", ")),
    };
    let _ = write!(
        out,
        "<details class=languages><summary>{shown}</summary><form>\
         <p class=quiet>{how}</p><p>",
        shown = fill(language, "Languages: {shown}", &[("shown", &shown)]),
        how = say(language, "In every project. None ticked shows all."),
    );
    for offered in &languages.offered {
        let checked = if languages.chosen.contains(offered) {
            " checked"
        } else {
            ""
        };
        let _ = write!(
            out,
            "<label><input type=checkbox name=language value=\"{offered}\"{checked}> {offered}</label> ",
            offered = escape(offered),
        );
    }
    let _ = write!(
        out,
        "</p><p><button>{}</button> <output></output></p></form></details>",
        say(language, "Show these")
    );
}

/// The reviews not delivered, each with why, the button that delivers it
/// again, and its receipt to open. The section is there with none too: the
/// script reads it anew once one is submitted.
fn undelivered(out: &mut String, language: Language, reviews: &[ReviewRow]) {
    out.push_str("<section id=reviews>");
    if !reviews.is_empty() {
        let named = say(language, "Reviews not delivered");
        let _ = write!(out, "<h2>{named}</h2><ol class=reviews>");
    }
    for review in reviews {
        let (state, _, why) = review.delivery.parts();
        let _ = write!(
            out,
            "<li>{badge} {why} {again} \
             <span class=quiet>{which}</span> \
             <button type=button class=submitted data-review={id}>{submitted}</button><br>{summary}</li>",
            badge = badge(language, state),
            why = escape(why.unwrap_or_default()),
            again = deliver_again(language, review.id),
            id = review.id,
            which = fill(
                language,
                "review #{id}, {time}",
                &[
                    ("id", &review.id.to_string()),
                    ("time", &time(review.submitted_at))
                ],
            ),
            submitted = say(language, "What you submitted"),
            summary = escape(&review.summary),
        );
    }
    if !reviews.is_empty() {
        out.push_str("</ol>");
    }
    out.push_str("</section>");
}

/// The open project's list, from its top: the reviews agents wait on, each
/// leading to its batch; those not delivered; the row of its text items,
/// those judged folded under it; its cards by group, each under its name with
/// its dot and count, those aligned folded; what is deleted, folded; and the
/// clashes, one row, folded. What was judged and what is deleted the script
/// reads once unfolded.
fn project(out: &mut String, language: Language, desked: &Desked) {
    let id = desked.project;
    let whole = inbox_page(id);
    for awaited in &desked.awaited {
        let waits = say(language, "An agent waits");
        let waits = format!("<b class=\"badge awaited\">{waits}</b>");
        let (batch, since) = (awaited.batch.to_string(), time(awaited.since));
        let said = fill(
            language,
            "{waits} for your review of batch #{batch}, since {since}",
            &[("waits", &waits), ("batch", &batch), ("since", &since)],
        );
        let _ = write!(
            out,
            "<p class=awaited data-review={review}><a href=\"{page}\">{said}</a></p>",
            review = awaited.review,
            page = batch_page(awaited.batch),
        );
    }
    undelivered(out, language, &desked.undelivered);
    if !desked.texts.is_empty() || desked.judged > 0 {
        let name = say(language, "Text to agree on");
        let said = ("texts", name, say(language, "What agents expect"));
        row(out, &whole, desked.texts.len(), said);
    }
    if desked.judged > 0 {
        let _ = write!(
            out,
            "<details class=judged data-opens=/api/projects/{id}/judged>\
             <summary>{named} <span class=quiet>{count}</span></summary><ol></ol></details>",
            named = say(language, "Judged"),
            count = desked.judged
        );
    }
    for group in Group::ALL {
        let cards = || desked.cards.iter().filter(|card| card.group == group);
        let count = cards().count();
        if count == 0 {
            continue;
        }
        let (dot, name) = group.said();
        let name = say(language, name);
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
            listed(out, language, &whole, card);
        }
        out.push_str("</ol>");
        out.push_str(close);
    }
    if desked.deleted != Count::default() {
        let _ = write!(
            out,
            "<details class=\"group gone\" data-opens=/api/projects/{id}/deleted>\
             <summary>{named} <span class=quiet>{count}</span></summary><ol></ol></details>",
            named = say(language, "Deleted"),
            count = counted(language, desked.deleted)
        );
    }
    let clashes = desked.clashes.len();
    if clashes > 0 {
        let _ = write!(
            out,
            "<details class=group><summary>{named} <span class=quiet>{clashes}</span></summary>",
            named = say(language, "Clashes")
        );
        row(out, &whole, clashes, clashing(language));
        out.push_str("</details>");
    }
}

/// The row of the clashes ([`row`]).
fn clashing(language: Language) -> (&'static str, &'static str, &'static str) {
    let name = say(language, "Two pictures at one path");
    ("clashes", name, say(language, "For an agent to fix"))
}

/// The list of `batch` alone: who asks, or whose it is, over its cards; its
/// clashes; and how many of its pictures it did not change, with the way to
/// see them, or to leave them out again.
fn batched(out: &mut String, language: Language, desked: &Desked, batch: &Batched) {
    let _ = write!(
        out,
        "<p class=whose>{said}<br><a href=\"{whole}\">{named}</a></p>",
        said = whose(language, batch),
        named = say(language, "Whole project"),
        whole = inbox_page(desked.project),
    );
    let narrow = batch_page(batch.id);
    let all = format!("{narrow}&amp;all=1");
    let page = if batch.all { &all } else { &narrow };
    out.push_str("<ol>");
    for card in &desked.cards {
        listed(out, language, page, card);
    }
    out.push_str("</ol>");
    if !desked.clashes.is_empty() {
        row(out, page, desked.clashes.len(), clashing(language));
    }
    if batch.unchanged == 0 {
        return;
    }
    let left = plural(language, batch.unchanged as usize, "picture");
    let left = [("pictures", left.as_str())];
    let (said, page, other) = if batch.all {
        (
            fill(language, "{pictures} of them unchanged.", &left),
            &narrow,
            say(language, "Only what it changed"),
        )
    } else {
        (
            fill(language, "{pictures} it did not change left out.", &left),
            &all,
            say(language, "Show them"),
        )
    };
    let _ = write!(
        out,
        "<p class=quiet>{said} <a href=\"{page}\">{other}</a></p>"
    );
}

/// The line across, over the flow, while the desk shows `batch` of project
/// `project` alone: that an agent waits, and for what; the way back to the
/// whole project, and what submits the review it waits on.
fn asks(out: &mut String, language: Language, project: i64, batch: &Batched) {
    let id = batch.id.to_string();
    let holds = [("batch", id.as_str())];
    let batch_said = if batch.all {
        fill(language, "Batch #{batch}: every picture of it", &holds)
    } else {
        fill(language, "Batch #{batch}: only what it changed", &holds)
    };
    let (said, submit) = match batch.review {
        Some(_) => (
            format!(
                "<b class=\"badge awaited\">{}</b>",
                if batch.all {
                    say(language, "An agent waits: every picture of its batch")
                } else {
                    say(language, "An agent waits: only what it asks about")
                }
            ),
            format!(
                "<button type=button class=submit>{}</button>",
                say(language, "Submit review")
            ),
        ),
        None => (format!("<b>{batch_said}</b>"), String::new()),
    };
    let _ = write!(
        out,
        "<div class=asks data-answered=\"{batch_said}\"><p>{said} <span class=quiet>{whose}</span></p>\
         <a href=\"{whole}\">{named}</a>{submit}</div>",
        whose = whose(language, batch),
        named = say(language, "Whole project"),
        whole = inbox_page(project),
    );
}

/// Whose `batch` is, where it was rendered and when; and while an agent
/// waits, what it wants.
fn whose(language: Language, batch: &Batched) -> String {
    let branch = batch.branch.as_deref();
    let branch = branch.unwrap_or(say(language, "(detached)"));
    let commit = batch.commit.as_deref().unwrap_or_default();
    let commit = escape(commit.get(..7).unwrap_or(commit));
    let holds = [
        ("who", escape(&batch.submitter)),
        ("branch", escape(branch)),
        ("commit", format!("<code>{commit}</code>")),
        ("batch", batch.id.to_string()),
        ("when", time(batch.created_at)),
    ];
    let holds = holds.each_ref().map(|(name, held)| (*name, held.as_str()));
    match batch.review {
        Some(_) => fill(
            language,
            "{who} on {branch} {commit} wants your review of batch #{batch}, {when}",
            &holds,
        ),
        None => fill(
            language,
            "{who} on {branch} {commit} added batch #{batch}, {when}",
            &holds,
        ),
    }
}

/// How much is deleted, in words, what it has none of left out: "1 flow, 12
/// pictures".
fn counted(language: Language, Count { flows, pictures }: Count) -> String {
    let mut said = Vec::new();
    if flows > 0 {
        said.push(plural(language, flows, "flow"));
    }
    if pictures > 0 {
        said.push(plural(language, pictures, "picture"));
    }
    said.join(say(language, ", "))
}

/// The row of `count` things that are no card of what the desk shows at
/// `page`, opened at `key`, called `name`, and `what` they are.
fn row(out: &mut String, page: &str, count: usize, (key, name, what): (&str, &str, &str)) {
    let _ = write!(
        out,
        "<ol><li><a class=listed href=\"{page}&amp;card={key}\"><span class=\"told many\">{count}</span>\
         <span class=words><b class=name>{name}</b><span class=counts>{what}</span></span>\
         <span class=tick aria-hidden=true></span></a></li></ol>",
    );
}

/// A card in the list of what the desk shows at `page`: the crop that tells it apart and its name, linked to
/// its place on the desk; the script says how its steps stand.
fn listed(out: &mut String, language: Language, page: &str, card: &Laid) {
    let name = match card.name.as_str() {
        ROOT => say(language, ROOT),
        name => name,
    };
    let _ = write!(
        out,
        "<li><a class=listed href=\"{page}&amp;card={address}\">\
         {crop}<span class=words><b class=name>{name}</b><span class=counts></span><span class=pips></span></span></a></li>",
        address = escape(&encoded(&card.key)),
        crop = crop(card),
        name = escape(name),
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
        None => ("told whole", (0, 0, width * 5 / 8, width * 15 / 32)),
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

#[cfg(test)]
mod tests {
    use lightbox_core::Languages;
    use lightbox_core::deleted::Count;
    use lightbox_core::desk::{Desk, Desked, News, Switched};
    use lightbox_core::display::Display;
    use lightbox_core::view::Project;

    /// The desk of one project, open, with `news` and nothing in it.
    fn desk(news: News) -> Desk {
        let project = Project {
            id: 1,
            project: "host/owner/app".to_owned(),
        };
        let name = "app".to_owned();
        Desk {
            projects: vec![Switched {
                project,
                name,
                news,
            }],
            languages: Languages::default(),
            display: Display::default(),
            said: lightbox_core::desk::said(),
            open: Some(Desked {
                project: 1,
                batch: None,
                awaited: Vec::new(),
                undelivered: Vec::new(),
                cards: Vec::new(),
                texts: Vec::new(),
                judged: 0,
                clashes: Vec::new(),
                changes: std::collections::BTreeMap::new(),
                deleted: Count::default(),
            }),
        }
    }

    /// The page `view` draws.
    fn drawn(view: &Desk) -> String {
        let mut out = String::new();
        super::page(&mut out, view);
        out
    }

    #[test]
    fn the_switcher_says_each_kind_of_news_there_is_in_order_agents_counted_past_one() {
        use lightbox_core::display::Language;
        let one = News {
            awaited: 1,
            ..News::default()
        };
        let all = News {
            awaited: 3,
            texts: 2,
            acted: 4,
            changed: 5,
            ..News::default()
        };
        let zh = News {
            acted: 2,
            changed: 5,
            ..News::default()
        };
        for (language, news, said) in [
            (Language::En, one, ">An agent waits<"),
            (
                Language::En,
                all,
                ">3 agents wait · 2 text items · 4 acted on · 5 changed<",
            ),
            (Language::Zh, zh, ">2 个已处理 · 5 个有改动<"),
        ] {
            let mut view = desk(news);
            view.display.language = language;
            let page = drawn(&view);
            assert!(page.contains(said), "{said}: {page}");
        }
    }

    #[test]
    fn the_judged_text_items_fold_under_their_count_only_when_there_are_any() {
        let mut view = desk(News::default());
        assert!(!drawn(&view).contains("class=judged"));
        view.open.as_mut().unwrap().judged = 4;
        let page = drawn(&view);
        let opens = "<details class=judged data-opens=/api/projects/1/judged>";
        assert!(page.contains(opens), "{page}");
        assert!(page.contains("Judged <span class=quiet>4</span>"), "{page}");
    }

    #[test]
    fn a_batch_shown_whole_counts_what_it_left_unchanged_and_leads_back_to_its_changes() {
        let mut view = desk(News::default());
        let batch = lightbox_core::desk::Batched {
            id: 7,
            review: None,
            submitter: "t".to_owned(),
            branch: None,
            commit: None,
            created_at: 0,
            unchanged: 2,
            all: false,
        };
        view.open.as_mut().unwrap().batch = Some(batch.clone());
        let narrow = drawn(&view);
        let left =
            "2 pictures it did not change left out. <a href=\"/?batch=7&amp;all=1\">Show them</a>";
        assert!(narrow.contains(left), "{narrow}");
        let all = lightbox_core::desk::Batched { all: true, ..batch };
        view.open.as_mut().unwrap().batch = Some(all);
        let whole = drawn(&view);
        let back = "2 pictures of them unchanged. <a href=\"/?batch=7\">Only what it changed</a>";
        assert!(whole.contains(back), "{whole}");
    }

    #[test]
    fn laid_json_escapes_script_comment_sequences_and_roundtrips() {
        let payload = "<!--<script>alert(1)</script>";
        let mut view = desk(News::default());
        let open = view.open.as_mut().unwrap();
        open.texts.push(lightbox_core::view::TextShown {
            id: 1,
            title: "t".to_owned(),
            body: payload.to_owned(),
            submitter: "a".to_owned(),
            branch: None,
            commit: None,
            created_at: 0,
            image: None,
            verdict: None,
            note: None,
        });
        open.changes.insert(1, vec![payload.to_owned()]);
        let page = drawn(&view);
        let start = "<script type=application/json id=laid>";
        let after = page.split_once(start).expect("laid script present").1;
        let json = after.split_once("</script>").expect("closing tag").0;
        assert!(!json.contains('<'), "raw '<' inside #laid: {json}");
        let parsed: Desk = serde_json::from_str(json).expect("#laid parses as Desk JSON");
        assert_eq!(parsed.open.as_ref().unwrap().texts[0].body, payload);
        assert_eq!(parsed.open.as_ref().unwrap().changes[&1], vec![payload]);
    }

    #[test]
    fn aligned_cards_fold_in_a_details_group_while_other_groups_stay_open() {
        use lightbox_core::alignment::Group;
        use lightbox_core::desk::Laid;
        let card = |key: &str, name: &str, group: Group| Laid {
            key: key.to_owned(),
            kind: "directory".to_owned(),
            name: name.to_owned(),
            description: String::new(),
            group,
            steps: Vec::new(),
            telling: None,
        };
        let mut view = desk(News::default());
        let open = view.open.as_mut().unwrap();
        open.cards
            .push(card("directory:changed", "Changed card", Group::Changed));
        open.cards
            .push(card("directory:aligned", "Aligned card", Group::Aligned));
        let page = drawn(&view);
        let aligned = page
            .split_once("<details class=group>")
            .and_then(|(_, rest)| rest.split_once("</details>"))
            .expect("aligned group folded in <details class=group>")
            .0;
        assert!(
            aligned.starts_with(
                "<summary><span class=\"dot aligned\" aria-hidden=true></span> Aligned <span class=quiet>1</span></summary><ol>"
            ),
            "{aligned}"
        );
        assert!(aligned.contains("Aligned card"), "{aligned}");
        assert!(!aligned.contains("Changed card"), "{aligned}");

        let changed = page
            .split_once("<section class=group>")
            .and_then(|(_, rest)| rest.split_once("</section>"))
            .expect("changed group open in <section class=group>")
            .0;
        assert!(
            changed.starts_with(
                "<h2><span class=\"dot changed\" aria-hidden=true></span> Changed since you looked <span class=quiet>1</span></h2><ol>"
            ),
            "{changed}"
        );
        assert!(changed.contains("Changed card"), "{changed}");
        assert!(!changed.contains("Aligned card"), "{changed}");
    }

    #[test]
    fn small_image_crop_multiplies_before_dividing() {
        use lightbox_core::alignment::{Alignment, Group};
        use lightbox_core::desk::{Drawn, Laid, Pic, Placed, Telling};
        use lightbox_core::view::Version;
        let card = Laid {
            key: "directory:tiny".to_owned(),
            kind: "directory".to_owned(),
            name: "tiny".to_owned(),
            description: String::new(),
            group: Group::Aligned,
            steps: vec![Placed {
                number: None,
                name: "icon".to_owned(),
                description: String::new(),
                gap: false,
                states: vec![Drawn {
                    state: String::new(),
                    only: None,
                    pictures: vec![Pic {
                        image: 1,
                        path: "icon.png".to_owned(),
                        variant: String::new(),
                        version: Version {
                            seq: 1,
                            sha256: "00".repeat(32),
                            width: 10,
                            height: 10,
                            scale: 1,
                            batch: 1,
                            created_at: 0,
                            previous: None,
                            verdict: None,
                            texts: Vec::new(),
                        },
                        baseline: None,
                        alignment: Alignment::default(),
                        looked: Alignment::default(),
                        outcome: None,
                        unseen: false,
                        said: None,
                        outline: None,
                        seen: None,
                    }],
                    folded: Vec::new(),
                }],
            }],
            telling: Some(Telling {
                step: 0,
                state: 0,
                picture: 0,
                area: None,
            }),
        };
        let html = super::crop(&card);
        assert!(
            html.contains("&quot;width&quot;:6,&quot;height&quot;:4"),
            "{html}"
        );
    }
}
