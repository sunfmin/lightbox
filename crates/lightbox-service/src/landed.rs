//! Which batches the inbox counts (ADR 0011): a project with a checkout on
//! this host, as `factorium checkout list` names it, and a proving branch
//! there waits for each of its batches to land, its commit reachable from
//! that branch as origin's was last fetched; asked of git in the checkout
//! until it is, then kept. A batch of a worktree with changes not
//! committed never lands. A project with no checkout, or no proving branch,
//! has no landing to wait for: every batch of it counts. `delivery::run`
//! starts factorium and git.

use std::collections::{BTreeMap, BTreeSet};

use agent_cli_runtime::Refusal;
use agent_cli_runtime::changes::Log;
use lightbox_core::changed::Batch;
use lightbox_core::delivery::checkout_of;
use rusqlite::Connection;
use rusqlite::TransactionBehavior::Immediate;

use crate::changed::Tracked;
use crate::delivery::{CheckoutsError, checkouts, run};
use crate::{Process, failed};

/// Marks landed, each with its change, every clean batch of `project`, else
/// of every project, whose commit its project's proving branch reaches now;
/// answers those of them that wait for their batches to land. When
/// `process`'s factorium is not there or lists no checkouts, none waits; a
/// failure refuses.
pub fn settle(
    process: &Process,
    connection: &mut Connection,
    project: Option<i64>,
) -> Result<BTreeSet<i64>, Refusal> {
    let mut waiting = BTreeSet::new();
    let mut landed = Vec::new();
    for (project, path, proving) in proved(process, connection, project)? {
        waiting.insert(project);
        for (commit, batches) in unlanded(connection, project)? {
            let args = [
                "-C",
                &path,
                "merge-base",
                "--is-ancestor",
                &commit,
                &proving,
            ];
            if run("git", &args, None).is_ok() {
                landed.extend(batches);
            }
        }
    }
    if !landed.is_empty() {
        let mut transaction = connection
            .transaction_with_behavior(Immediate)
            .map_err(failed)?;
        let mut edits = Vec::new();
        for batch in landed {
            let kept = Tracked::<Batch>::before(&transaction, batch)?;
            transaction
                .execute("UPDATE batches SET landed = 1 WHERE id = ?1", [batch])
                .map_err(failed)?;
            edits.extend(kept.after(&transaction)?);
        }
        transaction.append(&edits)?;
        transaction.commit().map_err(failed)?;
    }
    Ok(waiting)
}

/// Whether `project` waits for its batches to land, as [`settle`] answers it,
/// and marks none.
pub fn landing(
    process: &Process,
    connection: &Connection,
    project: i64,
) -> Result<BTreeSet<i64>, Refusal> {
    let proved = proved(process, connection, Some(project))?.into_iter();
    Ok(proved.map(|(project, _, _)| project).collect())
}

/// `project`, else every project, where it has a checkout with a proving
/// branch: its id, the checkout's path, and that branch as origin's was last
/// fetched there. None when `process`'s factorium is not there; an error
/// when it fails or answers invalid JSON.
fn proved(
    process: &Process,
    connection: &Connection,
    project: Option<i64>,
) -> Result<Vec<(i64, String, String)>, Refusal> {
    let projects: Vec<(i64, String)> = {
        let mut statement = connection
            .prepare("SELECT id, origin FROM projects WHERE ?1 IS NULL OR id = ?1 ORDER BY id")
            .map_err(failed)?;
        let rows = statement
            .query_map([project], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(failed)?;
        rows.collect::<Result<_, _>>().map_err(failed)?
    };
    let checkouts = match checkouts(process.tracker()) {
        Ok(checkouts) => checkouts,
        Err(CheckoutsError::Missing(_)) => return Ok(Vec::new()),
        Err(CheckoutsError::Failed(message)) => return Err(Refusal::Store { message }),
    };
    let mut proved = Vec::new();
    for (project, origin) in projects {
        let Some(checkout) = checkout_of(&origin, &checkouts) else {
            continue;
        };
        let Some(proving) = &checkout.proving else {
            continue;
        };
        let proving = format!("refs/remotes/origin/{proving}");
        let path = checkout.path.as_str();
        let tip = format!("{proving}^{{commit}}");
        if run(
            "git",
            &["-C", path, "rev-parse", "--verify", "--quiet", &tip],
            None,
        )
        .is_err()
        {
            continue;
        }
        proved.push((project, path.to_owned(), proving));
    }
    Ok(proved)
}

/// The batches of `project` not landed yet, clean and at a commit, by
/// their commit.
fn unlanded(connection: &Connection, project: i64) -> Result<BTreeMap<String, Vec<i64>>, Refusal> {
    let mut statement = connection
        .prepare_cached(
            "SELECT b.commit_sha, b.id FROM batches b
             WHERE b.landed = 0 AND b.dirty = 0 AND b.commit_sha IS NOT NULL
             AND b.project = ?1",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map([project], |row| Ok((row.get::<_, String>(0)?, row.get(1)?)))
        .map_err(failed)?;
    let mut by_commit: BTreeMap<String, Vec<i64>> = BTreeMap::new();
    for row in rows {
        let (commit, batch) = row.map_err(failed)?;
        // Only a commit's name goes to git, never an option; an empty one
        // git refuses, so it never lands.
        if !commit.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            continue;
        }
        by_commit.entry(commit).or_default().push(batch);
    }
    Ok(by_commit)
}
