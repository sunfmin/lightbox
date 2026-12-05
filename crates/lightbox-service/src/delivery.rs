//! A submitted review delivered (ADR 0001): `lightbox_core::delivery`
//! decides where it goes from its project and `factorium checkout list`,
//! `factorium issue add` files it, and the store keeps where it went. Only
//! [`run`] starts factorium and git.

use std::io::Write;
use std::process::{Command, Output, Stdio};

use agent_cli_runtime::Refusal;
use lightbox_core::Delivery;
use lightbox_core::delivery::{Checkout, Route, body, route, title};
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
            filed(&checkout, &title(review, &project), &body(review))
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
    let project: Option<String> = connection
        .query_row(
            "SELECT p.origin FROM projects p JOIN images i ON i.project = p.id
             JOIN versions v ON v.image = i.id
             WHERE v.id IN (SELECT version FROM verdicts WHERE review = ?1
                            UNION SELECT version FROM comments WHERE review = ?1
                            UNION SELECT bi.version FROM batch_images bi
                                  JOIN reviews r ON r.batch = bi.batch WHERE r.id = ?1)
             ORDER BY v.id LIMIT 1",
            [review],
            |row| row.get(0),
        )
        .optional()
        .map_err(failed)?;
    let awaited: Option<bool> = connection
        .query_row(
            "SELECT b.awaited FROM reviews r JOIN batches b ON b.id = r.batch WHERE r.id = ?1",
            [review],
            |row| row.get(0),
        )
        .optional()
        .map_err(failed)?;
    Ok((project, awaited.unwrap_or(false)))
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

/// The review filed as an issue on `checkout`: delivered as it, or
/// undelivered with what factorium said.
fn filed(checkout: &str, title: &str, body: &str) -> Delivery {
    let args = ["issue", "add", checkout, title, "--body-file", "-"];
    let number = run("factorium", &args, Some(body)).and_then(|output| {
        let answer: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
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

/// `program` with `args`, `stdin` written to it: its output when it exits
/// 0; else why not, with what it said.
fn run(program: &str, args: &[&str], stdin: Option<&str>) -> Result<Output, String> {
    let shown = format!("`{program} {}`", args[..args.len().min(2)].join(" "));
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("{shown} did not run: {error}"))?;
    if let Some(mut pipe) = child.stdin.take() {
        // A program that reads no stdin may have closed it: what it
        // answers says the rest.
        let _ = pipe.write_all(stdin.unwrap_or_default().as_bytes());
    }
    let output = child
        .wait_with_output()
        .map_err(|error| format!("{shown} did not run: {error}"))?;
    if output.status.success() {
        return Ok(output);
    }
    let said = match String::from_utf8_lossy(&output.stderr).trim() {
        "" => String::from_utf8_lossy(&output.stdout).trim().to_owned(),
        said => said.to_owned(),
    };
    Err(format!("{shown} failed ({}): {said}", output.status))
}
