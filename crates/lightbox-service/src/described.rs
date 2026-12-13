//! What the commits say changed in each picture a batch drew (ADR 0029): kept
//! with the version, and which changed pictures no commit says it of.

use std::collections::BTreeSet;

use agent_cli_runtime::Refusal;
use lightbox_core::alignment::differs;
use lightbox_core::described::{Said, Told, name, news};
use lightbox_core::view::Compared;
use lightbox_core::{Change, Seen};
use rusqlite::Connection;

use crate::alignment::beside;
use crate::browse::versions;
use crate::{Measured, Process, Read, difference};

/// What `told`, the trailers a batch comes after, says of `image`, which the
/// batch did `outcome` to, `measured` as it says: of a version made, what the
/// commits since the batch it is measured against say; one no commit said
/// anything of takes it from the first batch after that does. None for a
/// version that keeps what it has.
pub(crate) fn describe(
    told: &[Told],
    image: &Read<'_>,
    outcome: Change,
    measured: Option<&Measured>,
) -> Result<Option<Vec<Said>>, Refusal> {
    let known: Vec<String> = measured.map_or(Ok(Vec::new()), |one| json(&one.told))?;
    let news = news(told, &known, &image.path, image.shot);
    let takes = match outcome {
        Change::Changed => true,
        Change::New => !news.is_empty(),
        Change::Unchanged => measured.is_some_and(|one| one.silent),
        Change::Clash => false,
    };
    Ok(takes.then_some(news))
}

/// `image`, its version `seen`, of which no commit says what changed, beside
/// the version it was changed from.
pub(crate) fn unsaid(
    connection: &Connection,
    image: &Read<'_>,
    seen: &Seen,
    measured: &Measured,
) -> Result<Option<Compared>, Refusal> {
    let versions = versions(connection, measured.image)?;
    let made = versions.iter().find(|one| one.seq == seen.version);
    // One not made by this batch was changed from what its own measured.
    let from = made.map_or(seen.against, |made| made.previous);
    let before = versions.into_iter().find(|one| Some(one.seq) == from);
    Ok(before.map(|before| beside(before, image, seen.version)))
}

/// What a trailer calls each of `unsaid` that changed visibly, once each;
/// and each of `misplaced`, the lines git did not read as trailers, that
/// names one of them, by what it is of.
pub(crate) fn undescribed(
    process: &Process,
    unsaid: Vec<(&Read<'_>, Compared)>,
    misplaced: &[Told],
) -> Result<(Vec<String>, Vec<Told>), Refusal> {
    let mut names = BTreeSet::new();
    let mut named: Vec<Told> = Vec::new();
    for (image, mut compared) in unsaid {
        let name = name(&image.path, image.shot);
        // One variant that changed is enough to ask for its state's text.
        if names.contains(&name) {
            continue;
        }
        difference::measure_now(process, &mut compared, Some(image.bytes))?;
        if differs(&compared) {
            names.insert(name);
            for one in misplaced {
                if one.names(&image.path, image.shot) && !named.contains(one) {
                    named.push(one.clone());
                }
            }
        }
    }
    named.sort_by(|a, b| (&a.of, &a.commit).cmp(&(&b.of, &b.commit)));
    Ok((names.into_iter().collect(), named))
}

/// `texts` as the store writes them. A list of commits and texts, all
/// strings, always writes as JSON.
pub(crate) fn written(texts: &[Said]) -> String {
    serde_json::to_string(texts).unwrap_or_default()
}

/// What the store wrote as JSON, read back.
fn json<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, Refusal> {
    serde_json::from_str(text).map_err(|error| Refusal::Store {
        message: format!("what the commits said, `{text}`, does not read: {error}"),
    })
}

#[cfg(test)]
mod tests {
    use agent_cli_runtime::Refusal;

    #[test]
    fn what_the_store_wrote_that_does_not_read_is_refused_quoting_it() {
        let read: Vec<String> = super::json(r#"["Title: wider"]"#).unwrap();
        assert_eq!(read, ["Title: wider"]);
        let refusal = super::json::<Vec<String>>("[").unwrap_err();
        let Refusal::Store { message } = refusal else {
            panic!("not refused as the store's: {refusal:?}");
        };
        assert!(
            message.starts_with("what the commits said, `[`, does not read: EOF"),
            "{message}"
        );
    }
}
