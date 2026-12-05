//! A submitted review delivered (ADR 0001): `lightbox_core::delivery`
//! decides where it goes from its project and `factorium checkout list`,
//! `factorium issue add` files it, and the store keeps where it went;
//! `deliver` delivers one again that was not. Only [`output`] starts
//! factorium and git.

use std::io::Write;
use std::process::{Command, Output, Stdio};

use agent_cli_runtime::Refusal;
use lightbox_core::delivery::{
    Checkout, Redelivered, Route, body, distinct, duplicates, route, title,
};
use lightbox_core::{Answer, Delivery, Fault};
use rusqlite::{Connection, OptionalExtension, params};

use crate::browse::open;
use crate::{Process, failed};

/// Delivers review `review`, already in the store, and keeps where it
/// went: as an issue, to the `lightbox review` that waits for it, or
/// nowhere with the reason.
pub fn deliver(process: &Process, review: i64) -> Result<Delivery, Refusal> {
    let (project, awaited) = {
        let mut store = open(process)?;
        read(store.connection(), review)?
    };
    let routed = match (awaited, &project) {
        (false, Some(_)) => match checkouts() {
            Ok(checkouts) => route(project.as_deref(), false, &checkouts),
            Err(reason) => Route::Undelivered { reason },
        },
        _ => route(project.as_deref(), awaited, &[]),
    };
    let delivery = match routed {
        Route::Awaited => Delivery::Delivered { issue: None },
        Route::Undelivered { reason } => Delivery::Undelivered { reason },
        Route::Issue { checkout } => {
            let project = project.unwrap_or_default();
            filed(&checkout, review, &title(review, &project), &body(review))
        }
    };
    let (state, issue, reason) = delivery.parts();
    let mut store = open(process)?;
    store
        .connection()
        .execute(
            "UPDATE reviews SET delivery = ?2, issue = ?3, reason = ?4 WHERE id = ?1",
            params![review, state, issue, reason],
        )
        .map_err(failed)?;
    Ok(delivery)
}

/// Review `review`'s project, the origin of the first version it judged,
/// commented on, or its batch saw; and whether a `lightbox review` waits
/// on its batch.
fn read(connection: &Connection, review: i64) -> Result<(Option<String>, bool), Refusal> {
    connection
        .query_row(
            "SELECT (SELECT p.origin FROM projects p JOIN images i ON i.project = p.id
                     JOIN versions v ON v.image = i.id
                     WHERE v.id IN (SELECT version FROM verdicts WHERE review = r.id
                                    UNION SELECT version FROM comments WHERE review = r.id
                                    UNION SELECT version FROM batch_images WHERE batch = r.batch)
                     ORDER BY v.id LIMIT 1),
                    coalesce((SELECT awaited FROM batches WHERE id = r.batch), 0)
             FROM reviews r WHERE r.id = ?1",
            [review],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(failed)
}

/// The checkouts `factorium checkout list` answers, each with its origin;
/// or why they cannot be had.
fn checkouts() -> Result<Vec<Checkout>, String> {
    let listed = run("factorium", &["checkout", "list"], None)?;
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
            origin,
        });
    }
    Ok(checkouts)
}

/// Review `review` filed as an issue on `checkout`: delivered as it, or
/// undelivered with what factorium said. Refused `maybe_duplicate`, it is
/// filed again naming each issue the refusal lists distinct: a person's
/// review is no worker's finding.
fn filed(checkout: &str, review: i64, title: &str, body: &str) -> Delivery {
    let mut args: Vec<String> = ["issue", "add", checkout, title, "--body-file", "-"]
        .map(String::from)
        .to_vec();
    let mut answered = output("factorium", &args, Some(body));
    if let Ok(refused) = &answered
        && !refused.status.success()
    {
        let listed = duplicates(&refused.stdout, checkout);
        if !listed.is_empty() {
            for number in listed {
                args.push(String::from("--distinct-from"));
                args.push(distinct(number, review));
            }
            answered = output("factorium", &args, Some(body));
        }
    }
    let number = answered
        .and_then(|output| succeeded(&shown("factorium", &args), output))
        .and_then(|output| {
            let answer: serde_json::Value =
                serde_json::from_slice(&output.stdout).unwrap_or_default();
            answer["number"].as_i64().ok_or_else(|| {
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

/// `deliver`: review `review`, submitted, delivered again unless it is
/// delivered already; where it went, and whether that changed.
pub fn redeliver(process: &Process, review: i64) -> Result<Answer, Refusal> {
    let was: Option<Delivery> = open(process)?
        .connection()
        .query_row(
            "SELECT delivery, issue, reason FROM reviews
             WHERE id = ?1 AND submitted_at IS NOT NULL",
            [review],
            |row| {
                Ok(Delivery::of(
                    &row.get::<_, String>(0)?,
                    row.get(1)?,
                    row.get(2)?,
                ))
            },
        )
        .optional()
        .map_err(failed)?
        .flatten();
    let Some(was) = was else {
        let fault = Fault::not_found(&format!("submitted review {review}"));
        return Ok(Answer::refused(vec![fault]));
    };
    let delivery = match was {
        Delivery::Delivered { .. } => was.clone(),
        _ => deliver(process, review)?,
    };
    Ok(Answer::Redelivered(Redelivered {
        review,
        changed: delivery != was,
        delivery,
    }))
}

/// How a run of `program` with `args` is named: the program and its first
/// two arguments.
fn shown<S: AsRef<str>>(program: &str, args: &[S]) -> String {
    let first: Vec<&str> = args.iter().take(2).map(AsRef::as_ref).collect();
    format!("`{program} {}`", first.join(" "))
}

/// `program` with `args`, `stdin` written to it: its output when it exits
/// 0; else why not, with what it said.
fn run(program: &str, args: &[&str], stdin: Option<&str>) -> Result<Output, String> {
    output(program, args, stdin).and_then(|output| succeeded(&shown(program, args), output))
}

/// `output` of the run `shown` names when it exited 0; else why not, with
/// what it said.
fn succeeded(shown: &str, output: Output) -> Result<Output, String> {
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
fn output<S: AsRef<std::ffi::OsStr> + AsRef<str>>(
    program: &str,
    args: &[S],
    stdin: Option<&str>,
) -> Result<Output, String> {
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
