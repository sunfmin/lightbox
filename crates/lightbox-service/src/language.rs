//! The languages the person reads the pages in (ADR 0012): the store's one
//! row of settings, and the languages its pictures were rendered in.

use agent_cli_runtime::Refusal;
use agent_cli_runtime::changes::Log;
use lightbox_core::changed::Settings;
use lightbox_core::language::{DIMENSION, choice};
use lightbox_core::{Answer, Languages};
use rusqlite::{Connection, params};

use crate::browse::open;
use crate::changed::Tracked;
use crate::{Process, changed, failed, write};

/// The id of the one row of settings.
const ONE: i64 = 1;

/// `languages`: those chosen, set to `choose` first when given, its change
/// appended, and those any project's pictures offer.
pub fn languages(process: &Process, choose: Option<Vec<String>>) -> Result<Answer, Refusal> {
    let mut store = open(process)?;
    if let Some(choose) = choose {
        let chosen = match choice(choose) {
            Ok(chosen) => chosen,
            Err(language) => {
                return Ok(Answer::usage(format!(
                    "`{language}` is no language tag, such as `en` or `zh-Hans`"
                )));
            }
        };
        let mut transaction = write(&mut store, false)?;
        let settings = Tracked::<Settings>::before(&transaction, ONE)?;
        transaction
            .execute(
                "UPDATE settings SET languages = ?2 WHERE id = ?1",
                params![ONE, serde_json::Value::from(chosen).to_string()],
            )
            .map_err(failed)?;
        let edits: Vec<_> = settings.after(&transaction)?.into_iter().collect();
        transaction.append(&edits)?;
        transaction.commit().map_err(failed)?;
    }
    offered(store.connection(), None).map(Answer::Languages)
}

/// The languages chosen, and those the pictures of `project`, else of
/// every project, offer.
pub fn offered(connection: &Connection, project: Option<i64>) -> Result<Languages, Refusal> {
    let chosen = chosen(connection)?;
    let mut statement = connection
        .prepare(
            "SELECT DISTINCT json_extract(bi.variants, '$.' || ?2) AS language
             FROM batch_images bi JOIN images i ON i.id = bi.image
             WHERE (?1 IS NULL OR i.project = ?1) AND language IS NOT NULL",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map(params![project, DIMENSION], |row| row.get(0))
        .map_err(failed)?;
    let rendered: Vec<String> = rows.collect::<Result<_, _>>().map_err(failed)?;
    Ok(Languages::new(chosen, &rendered))
}

/// The languages the person chose, in their order; none for every
/// language.
pub fn chosen(connection: &Connection) -> Result<Vec<String>, Refusal> {
    let settings: Option<Settings> = changed::read(connection, ONE)?;
    Ok(settings.map_or_else(Vec::new, |settings| settings.languages))
}
