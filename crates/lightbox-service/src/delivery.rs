//! A submitted review delivered (ADR 0033): `lightbox_core::delivery`
//! decides where it goes from its project and `factorium checkout list`,
//! `factorium issue comment` joins it to an earlier review's issue or
//! `factorium issue add` files it, and the store keeps where it went;
//! `deliver` delivers one again that was not. Only [`spawn`] starts
//! factorium and git.

use std::fs::File;
use std::io::Write;
use std::process::{Command, Output, Stdio};

use agent_cli_runtime::Refusal;
use agent_cli_runtime::changes::Log;
use lightbox_core::Delivery;
use lightbox_core::agent::TRACKER;
use lightbox_core::delivery::{
    Checkout, Issue, Redelivered, Route, added, comment, duplicates, issue, joinable, route,
    takes_no_work, titled,
};
use rusqlite::TransactionBehavior::Immediate;
use rusqlite::{Connection, OptionalExtension, params};

use crate::browse::open;
use crate::changed::Tracked;
use crate::{Process, beside, failed, io};

/// Delivers review `review`, submitted, unless it is delivered already,
/// and keeps where it went: to an issue, to the `lightbox review` that
/// waits for it, nowhere with the reason, or nowhere since it only passes
/// (ADR 0026), with the review's change
/// when it changed; and whether it did.
/// None when the store holds no such review. One delivery runs at a time,
/// so the next finds the issue this one filed.
pub fn deliver(process: &Process, review: i64) -> Result<Option<Redelivered>, Refusal> {
    let mut store = open(process)?;
    let _turn = turn(process)?;
    let read = read(store.connection(), review)?;
    let Some(Submitted {
        project,
        awaited,
        asks,
        was,
        mut asked,
        mut filing,
    }) = read
    else {
        return Ok(None);
    };
    let routed = match (&was, &project) {
        (Delivery::Delivered { .. }, _) => {
            return Ok(Some(Redelivered::of(review, was.clone(), &was)));
        }
        (_, Some(_)) if asks && !awaited => match checkouts() {
            Ok(checkouts) => route(project.as_deref(), awaited, asks, &checkouts),
            Err(error) => Route::Undelivered {
                reason: error.message(),
            },
        },
        _ => route(project.as_deref(), awaited, asks, &[]),
    };
    let delivery = match routed {
        Route::Awaited => Delivery::Delivered {
            issue: None,
            joined: false,
        },
        Route::Nothing => Delivery::NothingToActOn,
        Route::Undelivered { reason } => Delivery::Undelivered { reason },
        Route::Issue { checkout } => {
            let project = project.unwrap_or_default();
            placed(
                store.connection(),
                &checkout,
                review,
                &project,
                &was,
                &mut asked,
                &mut filing,
            )?
        }
    };
    keep(
        store.connection(),
        review,
        &delivery,
        asked.as_deref(),
        filing.as_deref(),
    )?;
    Ok(Some(Redelivered::of(review, delivery, &was)))
}

/// The turn to deliver, held until it is dropped or its process ends:
/// waits while another delivery to this store, of any process, has it.
fn turn(process: &Process) -> Result<File, Refusal> {
    let path = beside(process, "delivery.lock")?;
    File::options()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|file| file.lock().map(|()| file))
        .map_err(|error| io(&path, &error))
}

/// Writes where review `review` went, `asked`, the issue it was sent to as
/// a comment, and, while it is not delivered, `filing`, the checkout it was
/// being filed on, with its change.
fn keep(
    connection: &mut Connection,
    review: i64,
    delivery: &Delivery,
    asked: Option<&str>,
    filing: Option<&str>,
) -> Result<(), Refusal> {
    let (state, issue, reason) = delivery.parts();
    let filing = filing.filter(|_| !matches!(delivery, Delivery::Delivered { .. }));
    let mut transaction = connection
        .transaction_with_behavior(Immediate)
        .map_err(failed)?;
    let kept = Tracked::<lightbox_core::changed::Review>::before(&transaction, review)?;
    transaction
        .execute(
            "UPDATE reviews SET delivery = ?2, issue = ?3, reason = ?4, asked = ?5, filing = ?6
             WHERE id = ?1",
            params![review, state, issue, reason, asked, filing],
        )
        .map_err(failed)?;
    transaction.append(kept.after(&transaction)?.as_slice())?;
    transaction.commit().map_err(failed)
}

/// Review `review` joined, as a comment, to the newest issue of `checkout`
/// an earlier review of `project` went to that still takes work; filed as a
/// new one when none does; or undelivered, with why. `asked`, the issue a
/// comment was last made on, and `filing`, the checkout an issue is filed
/// on, are in the store before the comment is made or the issue filed,
/// beside where the review `was`: where its answer was not had, the next
/// delivery looks there first, so the review never gets a second home.
fn placed(
    connection: &mut Connection,
    checkout: &str,
    review: i64,
    project: &str,
    was: &Delivery,
    asked: &mut Option<String>,
    filing: &mut Option<String>,
) -> Result<Delivery, Refusal> {
    let text = comment(review);
    let undelivered = |reason| Ok(Delivery::Undelivered { reason });
    let delivered = |issue: &str| {
        Ok(Delivery::Delivered {
            issue: Some(issue.to_owned()),
            joined: true,
        })
    };
    if let Some(issue) = asked.as_deref() {
        match holds(issue, &text) {
            Ok(true) => return delivered(issue),
            Ok(false) => *asked = None,
            Err(reason) => return undelivered(reason),
        }
    }
    let new = issue(review, project);
    if let Some(on) = filing.take() {
        match list(&["issue", "list", on.as_str(), "--closed"]) {
            Ok(listed) => {
                if let Some(number) = titled(&listed, &new.title) {
                    return Ok(Delivery::Delivered {
                        issue: Some(format!("{on}#{number}")),
                        joined: false,
                    });
                }
            }
            Err(reason) => {
                *filing = Some(on);
                return undelivered(reason);
            }
        }
    }
    let reviews = issues(connection, project)?;
    let open = match list(&["issue", "list", checkout]) {
        Ok(listed) => listed,
        Err(reason) => return undelivered(reason),
    };
    for number in joinable(checkout, &reviews, &open) {
        let issue = format!("{checkout}#{number}");
        *asked = Some(issue.clone());
        keep(connection, review, was, asked.as_deref(), filing.as_deref())?;
        let number = number.to_string();
        let args = [
            "issue",
            "comment",
            checkout,
            &number,
            &text,
            "--unless-landing",
        ];
        match spawn(TRACKER, &args, None) {
            Ok(output) if takes_no_work(&answer(&output)) => *asked = None,
            commented => {
                return match commented.and_then(|output| checked(&shown(TRACKER, &args), output)) {
                    Ok(_) => delivered(&issue),
                    Err(reason) => undelivered(reason),
                };
            }
        }
    }
    *filing = Some(checkout.to_owned());
    keep(connection, review, was, asked.as_deref(), filing.as_deref())?;
    Ok(filed(checkout, review, &new))
}

/// Whether `issue`, `<checkout>#<n>`, holds the comment `text`; or why that
/// cannot be had.
fn holds(issue: &str, text: &str) -> Result<bool, String> {
    let (checkout, number) = issue.rsplit_once('#').unwrap_or((issue, ""));
    let shown = answer(&run(TRACKER, &["issue", "show", checkout, number], None)?);
    let Some(comments) = shown["comments"].as_array() else {
        return Err(format!(
            "`factorium issue show` answered no comments of {issue}"
        ));
    };
    let said = |comment: &serde_json::Value| comment["text"].as_str().map(str::trim) == Some(text);
    Ok(comments.iter().any(said))
}

/// The issues the delivered reviews of `project` went to.
fn issues(connection: &Connection, project: &str) -> Result<Vec<String>, Refusal> {
    let mut statement = connection
        .prepare(&format!(
            "SELECT DISTINCT r.issue FROM reviews r
             WHERE r.delivery = 'delivered' AND r.issue IS NOT NULL AND {PROJECT} = ?1"
        ))
        .map_err(failed)?;
    let rows = statement
        .query_map([project], |row| row.get(0))
        .map_err(failed)?;
    rows.collect::<Result<_, _>>().map_err(failed)
}

/// The project of review `r`, in SQL ([`Submitted::project`]).
const PROJECT: &str = "coalesce((SELECT p.origin FROM projects p JOIN images i ON i.project = p.id
                     JOIN versions v ON v.image = i.id
                     WHERE v.id IN (SELECT version FROM verdicts WHERE review = r.id
                                    UNION SELECT version FROM comments WHERE review = r.id
                                    UNION SELECT version FROM batch_images WHERE batch = r.batch)
                     ORDER BY v.id LIMIT 1),
                    (SELECT p.origin FROM text_verdicts tv JOIN texts t ON t.id = tv.text
                     JOIN projects p ON p.id = t.project WHERE tv.review = r.id
                     ORDER BY t.id LIMIT 1),
                    (SELECT p.origin FROM batches b JOIN projects p ON p.id = b.project
                     WHERE b.id = r.batch))";

/// A submitted review, as its delivery weighs it.
pub(crate) struct Submitted {
    /// The origin of the first version it judged, commented on, or its
    /// batch saw, else of the first text item it judged, else of its batch.
    pub project: Option<String>,
    /// Whether a `lightbox review` waits on its batch.
    awaited: bool,
    /// Whether it asks something of an agent: it holds a summary, a
    /// comment, a needs change or a text item's verdict.
    asks: bool,
    /// Where it went so far.
    pub was: Delivery,
    /// The issue it was last sent to as a comment, unless that was refused.
    asked: Option<String>,
    /// The checkout it was last being filed on as a new issue, unless it
    /// was delivered since.
    filing: Option<String>,
}

/// Submitted review `review`; none when the store holds no such review.
pub(crate) fn read(connection: &Connection, review: i64) -> Result<Option<Submitted>, Refusal> {
    connection
        .query_row(
            &format!(
                "SELECT {PROJECT},
                    coalesce((SELECT awaited FROM batches WHERE id = r.batch), 0),
                    r.delivery, r.issue, r.reason, r.summary,
                    EXISTS (SELECT 1 FROM comments WHERE review = r.id)
                    OR EXISTS (SELECT 1 FROM verdicts WHERE review = r.id AND verdict != 'pass')
                    OR EXISTS (SELECT 1 FROM text_verdicts WHERE review = r.id),
                    r.asked, r.filing
             FROM reviews r WHERE r.id = ?1 AND r.submitted_at IS NOT NULL"
            ),
            [review],
            |row| {
                let (project, awaited) = (row.get(0)?, row.get(1)?);
                let asked: Option<String> = row.get(7)?;
                let filing: Option<String> = row.get(8)?;
                let state: String = row.get(2)?;
                let was = Delivery::of(&state, row.get(3)?, row.get(4)?, asked.is_some());
                let summary: String = row.get(5)?;
                let asks = row.get(6)? || !summary.trim().is_empty();
                Ok(was.map(|was| Submitted {
                    project,
                    awaited,
                    asks,
                    was,
                    asked,
                    filing,
                }))
            },
        )
        .optional()
        .map(Option::flatten)
        .map_err(failed)
}

/// Why `factorium checkout list` could not answer its checkouts.
pub(crate) enum CheckoutsError {
    /// `factorium` is not on `PATH`.
    Missing(String),
    /// `factorium` failed to run, exited non-zero, or printed invalid JSON.
    Failed(String),
}

impl CheckoutsError {
    fn message(self) -> String {
        match self {
            CheckoutsError::Missing(message) | CheckoutsError::Failed(message) => message,
        }
    }
}

/// The checkouts `factorium checkout list` answers, each with its origin;
/// or why they cannot be had.
pub(crate) fn checkouts() -> Result<Vec<Checkout>, CheckoutsError> {
    let args = ["checkout", "list"];
    let name = shown(TRACKER, &args);
    let output = Command::new(TRACKER)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| {
            let message = format!("{name} did not run: {error}");
            if error.kind() == std::io::ErrorKind::NotFound {
                CheckoutsError::Missing(message)
            } else {
                CheckoutsError::Failed(message)
            }
        })?;
    let listed = parse_list(&name, output).map_err(CheckoutsError::Failed)?;
    let mut checkouts = Vec::new();
    for row in listed.as_array().into_iter().flatten() {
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
    match answered.and_then(|output| checked(&shown(TRACKER, &args), output)) {
        Ok(output) => added(
            checkout,
            &answer(&output),
            &String::from_utf8_lossy(&output.stdout),
        ),
        Err(reason) => Delivery::Undelivered { reason },
    }
}

/// Runs `TRACKER` with `args` and parses its stdout as a JSON array;
/// or why it cannot be had.
fn list(args: &[&str]) -> Result<serde_json::Value, String> {
    parse_list(&shown(TRACKER, args), spawn(TRACKER, args, None)?)
}

/// Checks `output` of the run `name` names and parses its stdout as a JSON
/// array; or why it cannot be had.
fn parse_list(name: &str, output: Output) -> Result<serde_json::Value, String> {
    let listed = checked(name, output)?;
    let value: serde_json::Value = serde_json::from_slice(&listed.stdout)
        .map_err(|error| format!("{name} answered no JSON: {error}"))?;
    if !value.is_array() {
        return Err(format!("{name} answered no list"));
    }
    Ok(value)
}

/// What `output` says on stdout, as JSON; null for what is none.
fn answer(output: &Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout).unwrap_or_default()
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
