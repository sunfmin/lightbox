//! What the person set of the desk: the store's one row of settings.

use agent_cli_runtime::Refusal;
use agent_cli_runtime::changes::Log;
use agent_cli_runtime::db::Store;
use lightbox_core::changed::Settings;
use lightbox_core::display::{Appearance, Display, Language, Theme, Width};
use rusqlite::{Connection, params};

use crate::browse::open;
use crate::changed::Tracked;
use crate::{Process, changed, failed, write};

/// The id of the one row of settings.
const ONE: i64 = 1;

/// The settings as the store holds them.
pub fn read(connection: &Connection) -> Result<Settings, Refusal> {
    changed::read(connection, ONE)?.ok_or_else(|| Refusal::Store {
        message: String::from("the store holds no row of settings"),
    })
}

/// The settings as `edit` leaves them, written with their change, if any.
pub fn change(store: &mut Store, edit: impl FnOnce(&mut Settings)) -> Result<(), Refusal> {
    let mut transaction = write(store, false)?;
    let tracked = Tracked::<Settings>::before(&transaction, ONE)?;
    let mut settings = read(&transaction)?;
    edit(&mut settings);
    transaction
        .execute(
            "UPDATE settings SET languages = ?2, width = ?3, appearance = ?4, theme = ?5,
                 desk_language = ?6 WHERE id = ?1",
            params![
                ONE,
                serde_json::Value::from(settings.languages).to_string(),
                settings.width.name(),
                settings.appearance.name(),
                settings.theme.name(),
                settings.desk_language.name(),
            ],
        )
        .map_err(failed)?;
    let edits: Vec<_> = tracked.after(&transaction)?.into_iter().collect();
    transaction.append(&edits)?;
    transaction.commit().map_err(failed)
}

/// `display`: the width and the appearance chosen (ADR 0025), and the desk's
/// theme (ADR 0030) and language (ADR 0031), each set first when given.
pub fn display(
    process: &Process,
    width: Option<Width>,
    appearance: Option<Appearance>,
    theme: Option<Theme>,
    language: Option<Language>,
) -> Result<Display, Refusal> {
    let mut store = open(process)?;
    if width.is_some() || appearance.is_some() || theme.is_some() || language.is_some() {
        change(&mut store, |settings| {
            settings.width = width.unwrap_or(settings.width);
            settings.appearance = appearance.unwrap_or(settings.appearance);
            settings.theme = theme.unwrap_or(settings.theme);
            settings.desk_language = language.unwrap_or(settings.desk_language);
        })?;
    }
    Ok(read(store.connection())?.display())
}
