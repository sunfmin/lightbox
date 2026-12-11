//! What is missing of a project (ADR 0032): the pictures it draws now read
//! from the store, and `lightbox_core::gap` decides.

use std::collections::{BTreeMap, BTreeSet};

use agent_cli_runtime::Refusal;
use lightbox_core::Batch;
use lightbox_core::deleted::under;
use lightbox_core::gap::{Asked, Drawn, Gap, Next, once_landed};
use rusqlite::{Connection, params};

use crate::browse::deleted::{gone, parsed};
use crate::browse::{open, project_id};
use crate::landed::{landing, settle};
use crate::language::chosen;
use crate::{Process, failed, variant_set};

/// `next`: the gaps of the project `asked` for, as tasks; one the store does
/// not hold draws nothing.
pub fn next(process: &Process, asked: &Asked) -> Result<Next, Refusal> {
    let mut store = open(process)?;
    let connection = store.connection();
    let pictures = match project_id(connection, &asked.project)? {
        Some(id) => {
            let landing = settle(process, connection, Some(id))?;
            drawn(connection, id, &landing)?
        }
        None => Vec::new(),
    };
    let chosen = chosen(connection)?;
    Ok(lightbox_core::gap::next(asked, &pictures, &chosen))
}

/// The gaps of `project` once `batch`, not written yet, lands. It marks no
/// batch landed, so a dry run reads as the write does.
pub fn gaps(
    process: &Process,
    connection: &Connection,
    project: &str,
    batch: &Batch,
) -> Result<Vec<Gap>, Refusal> {
    let landed = match project_id(connection, project)? {
        Some(id) => drawn(connection, id, &landing(process, connection, id)?)?,
        None => Vec::new(),
    };
    let pictures = once_landed(landed, batch);
    let chosen = chosen(connection)?;
    Ok(lightbox_core::gap::gaps(
        &pictures,
        &batch.declared,
        &chosen,
    ))
}

/// The pictures of project `id`, each as the latest batch that drew it
/// recorded it, only those landed when the project is in `landing` (ADR
/// 0015). Left out are one deleted (ADR 0016), and one no manifest names
/// that no run of its directory drew last: a file given alone once, which
/// nothing says a test still draws.
fn drawn(connection: &Connection, id: i64, landing: &BTreeSet<i64>) -> Result<Vec<Drawn>, Refusal> {
    let gone = gone(connection, id, landing)?;
    // SQLite answers the other columns from the row that holds the `max`.
    let mut statement = connection
        .prepare(
            "SELECT i.id, i.path, max(bi.batch), bi.screen, bi.state, bi.variants,
                 b.directories
             FROM images i JOIN batch_images bi ON bi.image = i.id
             JOIN batches b ON b.id = bi.batch
             WHERE i.project = ?1 AND (b.landed = 1 OR NOT ?2) GROUP BY i.id ORDER BY i.path",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map(params![id, landing.contains(&id)], |row| {
            let image: (i64, String, i64) = (row.get(0)?, row.get(1)?, row.get(2)?);
            let screen: Option<String> = row.get(3)?;
            let shows = screen.zip(row.get::<_, Option<String>>(4)?);
            let recorded: (Option<String>, String) = (row.get(5)?, row.get(6)?);
            Ok((image, shows, recorded))
        })
        .map_err(failed)?;
    let mut drawn = Vec::new();
    for row in rows {
        let ((image, path, batch), shows, (variants, directories)) = row.map_err(failed)?;
        let run = || -> Result<bool, Refusal> {
            let given: Vec<String> = parsed(batch, &directories)?;
            Ok(given.iter().any(|given| under(&path, given)))
        };
        if gone.images.contains_key(&image) || (shows.is_none() && !run()?) {
            continue;
        }
        let variant = match variants {
            Some(key) => variant_set(&key, batch, &path)?,
            None => BTreeMap::new(),
        };
        drawn.push(Drawn {
            path,
            shows,
            variant,
        });
    }
    Ok(drawn)
}
