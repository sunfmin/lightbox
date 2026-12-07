//! A submitted review delivered (ADR 0001): `lightbox_core::delivery`
//! decides where it goes from its project and `factorium checkout list`,
//! `factorium issue add` files it, and the store keeps where it went;
//! `deliver` delivers one again that was not. Only [`spawn`] starts
//! factorium and git.

use std::io::Write;
use std::process::{Command, Output, Stdio};

use agent_cli_runtime::Refusal;
use agent_cli_runtime::changes::Log;
use lightbox_core::Delivery;
use lightbox_core::agent::TRACKER;
use lightbox_core::delivery::{Checkout, Issue, Redelivered, Route, duplicates, issue, route};
use rusqlite::TransactionBehavior::Immediate;
use rusqlite::{Connection, OptionalExtension, params};

use crate::browse::open;
use crate::changed::Tracked;
use crate::{Process, failed};

/// Delivers review `review`, submitted, unless it is delivered already,
/// and keeps where it went: as an issue, to the `lightbox review` that
/// waits for it, nowhere with the reason, or nowhere since it only passes
/// (ADR 0018), with the review's change
/// when it changed; and whether it did.
/// None when the store holds no such review.
pub fn deliver(process: &Process, review: i64) -> Result<Option<Redelivered>, Refusal> {
    let read = {
        let mut store = open(process)?;
        read(store.connection(), review)?
    };
    let Some(Submitted {
        project,
        awaited,
        asks,
        was,
    }) = read
    else {
        return Ok(None);
    };
    let routed = match (&was, &project) {
        (Delivery::Delivered { .. }, _) => {
            let delivery = was.clone();
            return Ok(Some(Redelivered {
                review,
                delivery,
                changed: false,
            }));
        }
        (_, Some(_)) if asks && !awaited => match checkouts() {
            Ok(checkouts) => route(project.as_deref(), awaited, asks, &checkouts),
            Err(reason) => Route::Undelivered { reason },
        },
        _ => route(project.as_deref(), awaited, asks, &[]),
    };
    let delivery = match routed {
        Route::Awaited => Delivery::Delivered { issue: None },
        Route::Nothing => Delivery::NothingToActOn,
        Route::Undelivered { reason } => Delivery::Undelivered { reason },
        Route::Issue { checkout } => {
            let project = project.unwrap_or_default();
            filed(&checkout, review, &issue(review, &project))
        }
    };
    let (state, issue, reason) = delivery.parts();
    let mut store = open(process)?;
    let mut transaction = store
        .connection()
        .transaction_with_behavior(Immediate)
        .map_err(failed)?;
    let kept = Tracked::<lightbox_core::changed::Review>::before(&transaction, review)?;
    transaction
        .execute(
            "UPDATE reviews SET delivery = ?2, issue = ?3, reason = ?4 WHERE id = ?1",
            params![review, state, issue, reason],
        )
        .map_err(failed)?;
    transaction.append(kept.after(&transaction)?.as_slice())?;
    transaction.commit().map_err(failed)?;
    let changed = delivery != was;
    Ok(Some(Redelivered {
        review,
        delivery,
        changed,
    }))
}

/// A submitted review, as its delivery weighs it.
pub(crate) struct Submitted {
    /// The origin of the first version it judged, commented on, or its
    /// batch saw, else of the first text item it judged.
    pub project: Option<String>,
    /// Whether a `lightbox review` waits on its batch.
    awaited: bool,
    /// Whether it asks something of an agent: it holds a summary, a
    /// comment, a needs change or a text item's verdict.
    asks: bool,
    /// Where it went so far.
    pub was: Delivery,
}

/// Submitted review `review`; none when the store holds no such review.
pub(crate) fn read(connection: &Connection, review: i64) -> Result<Option<Submitted>, Refusal> {
    connection
        .query_row(
            "SELECT coalesce((SELECT p.origin FROM projects p JOIN images i ON i.project = p.id
                     JOIN versions v ON v.image = i.id
                     WHERE v.id IN (SELECT version FROM verdicts WHERE review = r.id
                                    UNION SELECT version FROM comments WHERE review = r.id
                                    UNION SELECT version FROM batch_images WHERE batch = r.batch)
                     ORDER BY v.id LIMIT 1),
                    (SELECT p.origin FROM text_verdicts tv JOIN texts t ON t.id = tv.text
                     JOIN projects p ON p.id = t.project WHERE tv.review = r.id
                     ORDER BY t.id LIMIT 1)),
                    coalesce((SELECT awaited FROM batches WHERE id = r.batch), 0),
                    r.delivery, r.issue, r.reason, r.summary,
                    EXISTS (SELECT 1 FROM comments WHERE review = r.id)
                    OR EXISTS (SELECT 1 FROM verdicts WHERE review = r.id AND verdict != 'pass')
                    OR EXISTS (SELECT 1 FROM text_verdicts WHERE review = r.id)
             FROM reviews r WHERE r.id = ?1 AND r.submitted_at IS NOT NULL",
            [review],
            |row| {
                let (project, awaited) = (row.get(0)?, row.get(1)?);
                let was = Delivery::of(&row.get::<_, String>(2)?, row.get(3)?, row.get(4)?);
                let summary: String = row.get(5)?;
                let asks = row.get(6)? || !summary.trim().is_empty();
                Ok(was.map(|was| Submitted {
                    project,
                    awaited,
                    asks,
                    was,
                }))
            },
        )
        .optional()
        .map(Option::flatten)
        .map_err(failed)
}

/// The checkouts `factorium checkout list` answers, each with its origin;
/// or why they cannot be had.
pub(crate) fn checkouts() -> Result<Vec<Checkout>, String> {
    let listed = run(TRACKER, &["checkout", "list"], None)?;
    let listed: serde_json::Value = serde_json::from_slice(&listed.stdout)
        .map_err(|error| format!("`factorium checkout list` answered no JSON: {error}"))?;
    let Some(rows) = listed.as_array() else {
        return Err(String::from("`factorium checkout list` answered no list"));
    };
    let mut checkouts = Vec::new();
    for row in rows {
        let (Some(name), Some(path)) = (row["name"].as_str(), row["path"].as_str()) else {
            continue;
        };
        let origin = run("git", &["-C", path, "remote", "get-url", "origin"], None).ok();
        let origin = origin.map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned());
        checkouts.push(Checkout {
            name: name.to_owned(),
            path: path.to_owned(),
            proving: row["proving"].as_str().map(str::to_owned),
            origin,
        });
    }
    Ok(checkouts)
}

/// Review `review` filed as an issue on `checkout`: delivered as it, or
/// undelivered with what factorium said. Refused `maybe_duplicate`, it is
/// filed again naming each issue the refusal lists distinct: a person's
/// review is no worker's finding.
fn filed(checkout: &str, review: i64, issue: &Issue) -> Delivery {
    let Issue { title, body } = issue;
    let args = ["issue", "add", checkout, title, "--body-file", "-"];
    let answer = |output: &Output| -> serde_json::Value {
        serde_json::from_slice(&output.stdout).unwrap_or_default()
    };
    let first = spawn(TRACKER, &args, Some(body));
    let whys: Vec<String> = match &first {
        Ok(output) => duplicates(&answer(output), checkout),
        Err(_) => Vec::new(),
    }
    .into_iter()
    .map(|number| {
        format!("{number}: a person's review of renders in lightbox (review {review}), not a worker's finding")
    })
    .collect();
    let answered = if whys.is_empty() {
        first
    } else {
        let mut again = args.to_vec();
        for why in &whys {
            again.extend(["--distinct-from", why]);
        }
        spawn(TRACKER, &again, Some(body))
    };
    let number = answered
        .and_then(|output| checked(&shown(TRACKER, &args), output))
        .and_then(|output| {
            answer(&output)["number"].as_i64().ok_or_else(|| {
                let said = String::from_utf8_lossy(&output.stdout);
                format!(
                    "`factorium issue add {checkout}` answered no number: {}",
                    said.trim()
                )
            })
        });
    match number {
        Ok(number) => Delivery::Delivered {
            issue: Some(format!("{checkout}#{number}")),
        },
        Err(reason) => Delivery::Undelivered { reason },
    }
}

/// How a run of `program` with `args` is named: the program and its first
/// two arguments.
fn shown(program: &str, args: &[&str]) -> String {
    format!("`{program} {}`", args[..args.len().min(2)].join(" "))
}

/// `program` with `args`, `stdin` written to it: its output when it exits
/// 0; else why not, with what it said.
pub(crate) fn run(program: &str, args: &[&str], stdin: Option<&str>) -> Result<Output, String> {
    spawn(program, args, stdin).and_then(|output| checked(&shown(program, args), output))
}

/// `output` of the run `shown` names when it exited 0; else why not, with
/// what it said.
fn checked(shown: &str, output: Output) -> Result<Output, String> {
    if output.status.success() {
        return Ok(output);
    }
    let said = match String::from_utf8_lossy(&output.stderr).trim() {
        "" => String::from_utf8_lossy(&output.stdout).trim().to_owned(),
        said => said.to_owned(),
    };
    Err(format!("{shown} failed ({}): {said}", output.status))
}

/// `program` with `args`, `stdin` written to it: its output, however it
/// exited; or why it did not run.
fn spawn(program: &str, args: &[&str], stdin: Option<&str>) -> Result<Output, String> {
    let did_not_run =
        |error: std::io::Error| format!("{} did not run: {error}", shown(program, args));
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(did_not_run)?;
    if let Some(mut pipe) = child.stdin.take() {
        // A program that reads no stdin may have closed it: what it
        // answers says the rest.
        let _ = pipe.write_all(stdin.unwrap_or_default().as_bytes());
    }
    child.wait_with_output().map_err(did_not_run)
}
