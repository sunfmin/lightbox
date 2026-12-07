//! A project's Deleted page (ADR 0016): what its tests no longer draw, to
//! look back at; nothing on it asks for a verdict.

use std::fmt::Write;

use lightbox_core::deleted::{Count, Deleted, DeletedPicture, Gone, Moment};
use lightbox_core::view::Project;

use super::{GRID, escape, flow, nav, plural, scaled_down, time, values};

/// The link to `project`'s Deleted page with its `count`, after `before`;
/// nothing when nothing is deleted.
pub fn link(project: &Project, count: Count, before: &str) -> String {
    if count == Count::default() {
        return String::new();
    }
    format!(
        "{before}<a href=/projects/{id}/deleted>Deleted</a> <span class=quiet>{said}, no longer drawn</span>",
        id = project.id,
        said = said(count),
    )
}

/// `count` in words, what it has none of left out: "1 flow, 12 pictures".
fn said(count: Count) -> String {
    let said: Vec<String> = [(count.flows, "flow"), (count.pictures, "picture")]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, one)| plural(count, one))
        .collect();
    said.join(", ")
}

/// The page: its title.
pub fn page(out: &mut String, view: &Deleted) -> String {
    let title = String::from("deleted");
    nav(out, Some(&view.project), &[(&title, None)]);
    out.push_str(
        "<h1>Deleted</h1><p class=quiet>What the tests no longer draw and the flow file no longer declares, \
         the latest dropped first. Nothing here waits for you; drawn again, it is back with its history.</p>",
    );
    if view.flows.is_empty() && view.screens.is_empty() && view.directories.is_empty() {
        out.push_str("<p class=quiet>Nothing is deleted.</p>");
    }
    for gone in &view.flows {
        flow(out, &gone.flow, gone.gone.last.batch);
        let what = if gone.whole {
            "The flow is deleted"
        } else {
            "Only these steps are deleted: the flow stays"
        };
        let _ = write!(
            out,
            "<p class=quiet>{what}. {}</p>",
            when(&gone.gone, "Last declared")
        );
    }
    for screen in &view.screens {
        let _ = write!(out, "<h2>{}</h2><div class=grid>", escape(&screen.screen));
        for state in &screen.states {
            let Some((first, others)) = state.pictures.split_first() else {
                continue;
            };
            let mut more = String::new();
            if !others.is_empty() {
                let _ = write!(
                    more,
                    "<details class=others><summary>{}</summary><div class=grid>",
                    plural(others.len(), "other picture"),
                );
                for picture in others {
                    figure(&mut more, picture, &named(picture), "");
                }
                more.push_str("</div></details>");
            }
            let name = format!("<b>{}</b><br>{}", escape(&state.state), named(first));
            figure(out, first, &name, &more);
        }
        out.push_str("</div>");
    }
    for directory in &view.directories {
        let name = match directory.directory.as_str() {
            "" => "(the repo's root)",
            name => name,
        };
        let _ = write!(out, "<h2>{}</h2><div class=grid>", escape(name));
        for picture in &directory.pictures {
            figure(out, picture, &named(picture), "");
        }
        out.push_str("</div>");
    }
    title
}

/// What a picture is called: its variant, else its file's name.
fn named(picture: &DeletedPicture) -> String {
    if picture.variant.is_empty() {
        let file = picture.path.rsplit('/').next().unwrap_or_default();
        return format!("<span class=path>{}</span>", escape(file));
    }
    escape(&values(&picture.variant))
}

/// `picture` as last drawn, captioned `name`, when it went, and `more`,
/// both HTML.
fn figure(out: &mut String, picture: &DeletedPicture, name: &str, more: &str) {
    let _ = write!(
        out,
        "<figure><a href=/images/{image}/versions/{seq}><img loading=lazy {src} alt=\"\"></a>\
         <figcaption>{name}<br><span class=quiet>{when}</span>{more}</figcaption></figure>",
        image = picture.image,
        seq = picture.version.seq,
        src = scaled_down(&picture.version, GRID),
        when = when(&picture.gone, "Last drawn"),
    );
}

/// When a thing was `last` drawn or declared, and what dropped it.
fn when(gone: &Gone, last: &str) -> String {
    format!(
        "{last} {}; dropped {}",
        moment(&gone.last),
        moment(&gone.dropped)
    )
}

/// When, by which batch, at which commit.
fn moment(moment: &Moment) -> String {
    let commit = moment.commit.as_deref().unwrap_or_default();
    let at = match commit.get(..7).unwrap_or(commit) {
        "" => String::new(),
        commit => format!(" at <code>{}</code>", escape(commit)),
    };
    format!(
        "{time} by <a href=/batches/{batch}>#{batch}</a>{at}",
        time = time(moment.at),
        batch = moment.batch,
    )
}
