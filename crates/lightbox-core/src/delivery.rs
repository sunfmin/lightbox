//! How a submitted review reaches an agent without one waiting for it
//! (ADR 0001): as one factorium issue on the checkout whose origin is the
//! review's project, its body only the commands that print the feedback
//! and mark it done. What the store keeps of it, and what the pages show.

use serde::{Deserialize, Serialize};

use crate::{BINARY, project};

/// Where a review went: not yet anywhere, to an agent, or nowhere and why.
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
}

impl Delivery {
    /// How the store writes it: its state, its issue and its reason.
    pub fn parts(&self) -> (&'static str, Option<&str>, Option<&str>) {
        match self {
            Delivery::Pending => ("pending", None, None),
            Delivery::Delivered { issue } => ("delivered", issue.as_deref(), None),
            Delivery::Undelivered { reason } => ("undelivered", None, Some(reason.as_str())),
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
    for checkout in checkouts {
        let theirs = match &checkout.origin {
            Some(origin) => project(origin),
            None => None,
        };
        if theirs.as_deref() == Some(wanted) {
            return Some(checkout);
        }
    }
    None
}

/// Where a review goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// To the `lightbox review` that waits for it: no issue.
    Awaited,
    /// As an issue on the checkout named.
    Issue { checkout: String },
    /// Nowhere, the reason said.
    Undelivered { reason: String },
}

/// Where the review of `project`, none when its versions name none, goes:
/// to the `lightbox review` that waits for it when `awaited`; else to the
/// first of `checkouts` whose origin, normalized as a project is, is it.
pub fn route(project_of: Option<&str>, awaited: bool, checkouts: &[Checkout]) -> Route {
    if awaited {
        return Route::Awaited;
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

/// The title of the issue of review `review` of `project`.
pub fn title(review: i64, project: &str) -> String {
    format!("Act on lightbox review {review} of {project}'s screenshots")
}

/// The body of the issue of review `review`: only what to run. The
/// feedback stays in the store; the issue does not copy it.
pub fn body(review: i64) -> String {
    format!(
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
    )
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
