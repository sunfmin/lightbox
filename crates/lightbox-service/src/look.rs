//! The looks at each image (ADR 0026): how many, which version last.

use agent_cli_runtime::Refusal;
use agent_cli_runtime::changes::Log;
use lightbox_core::alignment::{Looked, looked};
use lightbox_core::changed::Look;
use lightbox_core::{Answer, Fault};
use rusqlite::{OptionalExtension, params};

use crate::browse::open;
use crate::{Process, changed, failed, now, write};

/// `look`: the person's look at version `seq` of `image`, at `at`, else now,
/// and no later than now, counted or not ([`looked`]), with its change.
pub fn look(process: &Process, image: i64, seq: i64, at: Option<i64>) -> Result<Answer, Refusal> {
    let mut store = open(process)?;
    let mut transaction = write(&mut store, false)?;
    let version: Option<i64> = transaction
        .query_row(
            "SELECT id FROM versions WHERE image = ?1 AND seq = ?2",
            [image, seq],
            |row| row.get(0),
        )
        .optional()
        .map_err(failed)?;
    let Some(version) = version else {
        let fault = Fault::not_found(&format!("image {image} version {seq}"));
        return Ok(Answer::refused(vec![fault]));
    };
    let before = changed::read::<Look>(&transaction, image)?;
    let after = looked(
        before.as_ref(),
        image,
        version,
        at.map_or(now(), |at| at.min(now())),
    );
    transaction
        .execute(
            "INSERT OR REPLACE INTO looks (image, count, version, counted_at, looked_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                image,
                after.count,
                version,
                after.counted_at,
                after.looked_at
            ],
        )
        .map_err(failed)?;
    let edit = changed::edit(image, before.as_ref(), Some(&after))?;
    transaction.append(edit.as_slice())?;
    transaction.commit().map_err(failed)?;
    Ok(Answer::Looked(Looked {
        image,
        looks: after.count,
        version: seq,
    }))
}
