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

/// A checkout factorium works, as `factorium checkout list` names it, and
/// its origin, as git answers it in the checkout; none where git does not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkout {
    pub name: String,
    pub origin: Option<String>,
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
    for checkout in checkouts {
        let theirs = match &checkout.origin {
            Some(origin) => project(origin),
            None => None,
        };
        if theirs.as_deref() == Some(wanted) {
            return Route::Issue {
                checkout: checkout.name.clone(),
            };
        }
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
         (its image, version, place, text, verdict and the summary) and marks it read.\n\
         2. Act on each comment.\n\
         3. For each, run `{BINARY} done <id> --note \"<what you did>\"`, `<id>` the comment's `id`.\n\n\
         Acceptance: every comment `{BINARY} feedback {review}` printed is marked done with its note."
    )
}

/// The issues of `checkout` factorium's refusal `maybe_duplicate` lists,
/// by number, from what `factorium issue add` printed on stdout,
/// `{"error": {"code", "message"}}`; none for any other answer. The
/// refusal lists them only in its message, each on a line of its own,
/// `- <checkout>#<n> "<title>", …`, the first lines of its body indented
/// under it, which are not read.
pub fn duplicates(stdout: &[u8], checkout: &str) -> Vec<u64> {
    let answer: serde_json::Value = serde_json::from_slice(stdout).unwrap_or_default();
    let error = &answer["error"];
    let mut listed = Vec::new();
    if error["code"].as_str() != Some("maybe_duplicate") {
        return listed;
    }
    let prefix = format!("- {checkout}#");
    for line in error["message"].as_str().unwrap_or_default().lines() {
        let Some(rest) = line.strip_prefix(prefix.as_str()) else {
            continue;
        };
        let digits = match rest.find(|c: char| !c.is_ascii_digit()) {
            Some(end) => rest.get(..end).unwrap_or_default(),
            None => rest,
        };
        if let Ok(number) = digits.parse::<u64>()
            && !listed.contains(&number)
        {
            listed.push(number);
        }
    }
    listed
}

/// What `--distinct-from` says of issue `number` for review `review`:
/// why the review is not it.
pub fn distinct(number: u64, review: i64) -> String {
    format!(
        "{number}: a person's review of renders in lightbox (review {review}), not a worker's finding"
    )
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
