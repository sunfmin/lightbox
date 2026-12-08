//! How a submitted review reaches an agent without one waiting for it
//! (ADR 0001): as one factorium issue on the checkout whose origin is the
//! review's project, its body only the commands that print the feedback
//! and mark it done. What the store keeps of it, and what the desk shows.

use serde::{Deserialize, Serialize};

use crate::{BINARY, project};

/// Where a review went: not yet anywhere, to an agent, nowhere and why, or
/// nowhere since it asks nothing of one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum Delivery {
    /// Submitted, not yet delivered.
    Pending,
    /// Delivered: as the factorium issue `issue` (`<checkout>#<n>`), or,
    /// with none, to the `lightbox review` that waited for it.
    Delivered { issue: Option<String> },
    /// Not delivered, `reason` saying why.
    Undelivered { reason: String },
    /// It only passes: no agent has anything to do, so none is told (ADR
    /// 0018).
    NothingToActOn,
}

impl Delivery {
    /// How the store writes it: its state, its issue and its reason.
    pub fn parts(&self) -> (&'static str, Option<&str>, Option<&str>) {
        match self {
            Delivery::Pending => ("pending", None, None),
            Delivery::Delivered { issue } => ("delivered", issue.as_deref(), None),
            Delivery::Undelivered { reason } => ("undelivered", None, Some(reason.as_str())),
            Delivery::NothingToActOn => ("nothing_to_act_on", None, None),
        }
    }

    /// What the store wrote, read back; none for a state it does not know.
    pub fn of(state: &str, issue: Option<String>, reason: Option<String>) -> Option<Delivery> {
        match state {
            "pending" => Some(Delivery::Pending),
            "delivered" => Some(Delivery::Delivered { issue }),
            "undelivered" => Some(Delivery::Undelivered {
                reason: reason.unwrap_or_default(),
            }),
            "nothing_to_act_on" => Some(Delivery::NothingToActOn),
            _ => None,
        }
    }
}

/// A checkout factorium works, as `factorium checkout list` names it, with
/// its path and its proving branch, none where it names none; and its
/// origin, as git answers it in the checkout, none where git does not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkout {
    pub name: String,
    pub path: String,
    pub proving: Option<String>,
    pub origin: Option<String>,
}

/// The first of `checkouts` whose origin, normalized as a project is, is
/// `wanted`.
pub fn checkout_of<'a>(wanted: &str, checkouts: &'a [Checkout]) -> Option<&'a Checkout> {
    checkouts
        .iter()
        .find(|checkout| checkout.origin.as_deref().and_then(project).as_deref() == Some(wanted))
}

/// Where a review goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// To the `lightbox review` that waits for it: no issue.
    Awaited,
    /// Nowhere: it only passes.
    Nothing,
    /// As an issue on the checkout named.
    Issue { checkout: String },
    /// Nowhere, the reason said.
    Undelivered { reason: String },
}

/// Where the review of `project`, none when its versions name none, goes:
/// to the `lightbox review` that waits for it when `awaited`; else nowhere
/// unless it `asks` something of an agent, more than passes; else to the
/// first of `checkouts` whose origin, normalized as a project is, is it.
pub fn route(project_of: Option<&str>, awaited: bool, asks: bool, checkouts: &[Checkout]) -> Route {
    if awaited {
        return Route::Awaited;
    }
    if !asks {
        return Route::Nothing;
    }
    let Some(wanted) = project_of else {
        let reason = String::from("the review judges no version, so it is of no project");
        return Route::Undelivered { reason };
    };
    if let Some(checkout) = checkout_of(wanted, checkouts) {
        return Route::Issue {
            checkout: checkout.name.clone(),
        };
    }
    let reason = format!("no checkout of `factorium checkout list` has the origin {wanted}");
    Route::Undelivered { reason }
}

/// An issue as a review is filed: its title and its body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issue {
    pub title: String,
    pub body: String,
}

/// The issue of review `review` of `project`, as it is filed and as its
/// receipt shows it. Its body is only what to run: the feedback stays in
/// the store; the issue does not copy it.
pub fn issue(review: i64, project: &str) -> Issue {
    let title = format!("Act on lightbox review {review} of {project}'s screenshots");
    let body = format!(
        "A person reviewed screenshots in lightbox; review {review} holds what they said.\n\n\
         1. Run `{BINARY} feedback {review}`: it prints each comment of the review not read yet \
         (its image, version, place, text and verdict), and the review's summary, what the person \
         said of the whole review, if not read yet, and each text item's verdict, accept or \
         ignore with the person's note, and marks them read. A review may have a summary and no \
         comment.\n\
         2. Act on each comment, on the summary, and on each text item: one accepted becomes a \
         baseline of yours.\n\
         3. For each comment, run `{BINARY} done <id> --note \"<what you did>\"`, `<id>` the \
         comment's `id`; for the summary, `{BINARY} done --summary {review} --note \"<what you did>\"`; \
         for each text item, `{BINARY} done --text <text> --note \"<what you did>\"`.\n\n\
         Acceptance: every comment, the summary and each text verdict `{BINARY} feedback {review}` \
         printed are marked done with their notes."
    );
    Issue { title, body }
}

/// The issues of `checkout` factorium's refusal `maybe_duplicate` lists,
/// by number, from what `factorium issue add` answered, `{"error":
/// {"code", "message"}}`; none for any other answer. The refusal lists
/// them only in its message, each on a line of its own, `- <checkout>#<n>
/// "<title>", …`, the first lines of its body indented under it, which are
/// not read.
pub fn duplicates(answer: &serde_json::Value, checkout: &str) -> Vec<u64> {
    let error = &answer["error"];
    let mut listed = Vec::new();
    let message = error["message"].as_str().unwrap_or_default();
    let prefix = format!("- {checkout}#");
    for line in message
        .lines()
        .filter(|_| error["code"] == "maybe_duplicate")
    {
        let Some(rest) = line.strip_prefix(prefix.as_str()) else {
            continue;
        };
        let digits = rest.split(|c: char| !c.is_ascii_digit()).next();
        if let Ok(number) = digits.unwrap_or_default().parse::<u64>()
            && !listed.contains(&number)
        {
            listed.push(number);
        }
    }
    listed
}

/// `deliver`'s answer: the review, where it went, and whether this run
/// changed that; a review already delivered is left as it is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Redelivered {
    pub review: i64,
    pub delivery: Delivery,
    pub changed: bool,
}
