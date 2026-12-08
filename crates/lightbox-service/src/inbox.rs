//! The inbox (ADR 0011): what waits for the person's verdict in every
//! project, as `lightbox inbox` counts it, and as the desk lays it, dealt
//! into cards (ADR 0017). The count and the desk deal what waits by one
//! function, [`dealt`], so they agree.

use std::collections::{BTreeMap, BTreeSet};

use agent_cli_runtime::Refusal;
use lightbox_core::card::{Home, Weighed, cover, home};
use lightbox_core::deleted::kept;
use lightbox_core::desk::{Clashing, Desk, Desked, clashing, key, laid};
use lightbox_core::language::{folds, waiting};
use lightbox_core::view::{
    Awaited, Card, Directory, Gathers, Inbox, Inboxed, Passes, Pending, Pendings, Project, Screen,
    ScreenState, Shown, Tally, Variant, Version, directory, inbox_page, pending,
};
use lightbox_core::{Change, Clash, Flow, Verdict, together};
use rusqlite::{Connection, OptionalExtension, params};

use crate::browse::deleted::gone;
use crate::browse::{
    Found, Of, beside, declared, names, open, project, show, shown_flows, used, versions_of,
};
use crate::landed::settle;
use crate::language::{chosen, offered};
use crate::{Process, difference, failed, rendered_in, settings, text, variant_set};

/// `inbox`: each project with an image waiting for the person's verdict
/// or a review an agent waits on, those an agent waits on first, then the
/// one waiting longest (ADR 0011), each with how many cards the desk shows of it.
pub fn inbox(process: &Process) -> Result<Inbox, Refusal> {
    let mut store = open(process)?;
    let landing = settle(store.connection(), None)?;
    let connection = store.connection();
    let mut by_project: BTreeMap<i64, Vec<Counted>> = BTreeMap::new();
    for counted in counted_images(connection, None, &landing)? {
        by_project.entry(counted.project).or_default().push(counted);
    }
    let mut waiting: BTreeMap<i64, Waiting> = BTreeMap::new();
    for (id, images) in &by_project {
        let waits: Vec<(Pending, i64)> = images.iter().filter_map(|image| image.waits).collect();
        if waits.is_empty() {
            continue;
        }
        let flows = declared_flows(connection, *id, &landing)?;
        let row = waiting.entry(*id).or_default();
        let places = dealt(&flows, images);
        let clashes = (places.iter())
            .filter(|place| matches!(place, Place::Clash(_)))
            .count();
        row.cards = u32::try_from(places.len() - clashes).unwrap_or(u32::MAX);
        row.clashes = u32::try_from(clashes).unwrap_or(u32::MAX);
        for (why, since) in waits {
            row.pending.add(why);
            row.since = Some(row.since.map_or(since, |first| first.min(since)));
        }
    }
    for (id, count, first) in text::waiting(connection)? {
        let row = waiting.entry(id).or_default();
        row.pending.text = count;
        row.since = Some(row.since.map_or(first, |since| since.min(first)));
    }
    for (id, awaited) in awaited(connection)? {
        waiting.entry(id).or_default().awaited.push(awaited);
    }
    let mut inbox = Vec::new();
    for (id, row) in waiting {
        if let Some(project) = project(connection, id)? {
            inbox.push(inboxed(project, row));
        }
    }
    inbox.sort_by_key(|row| {
        (
            row.awaited.is_empty(),
            row.since.unwrap_or(i64::MAX),
            row.project.id,
        )
    });
    Ok(Inbox { inbox })
}

/// What waits in one project, as [`inbox`] gathers it.
#[derive(Default)]
struct Waiting {
    pending: Pendings,
    since: Option<i64>,
    awaited: Vec<Awaited>,
    cards: u32,
    clashes: u32,
}

/// `project` in the inbox, `waiting` there.
fn inboxed(project: Project, waiting: Waiting) -> Inboxed {
    Inboxed {
        page: inbox_page(project.id),
        project,
        pending: waiting.pending,
        since: waiting.since,
        awaited: waiting.awaited,
        cards: waiting.cards,
        clashes: waiting.clashes,
    }
}

/// The card an address on the desk names: its project and its key.
pub struct Opened {
    pub project: i64,
    pub card: String,
}

/// `serve`'s first page, the desk (ADR 0021): [`inbox`]'s answer, and each
/// of its projects, in its order, laid out. The card `opened` is there
/// though nothing on it waits, its project then last, so the person stays on
/// it when they choose another width or appearance (ADR 0025).
pub fn desk(process: &Process, opened: Option<&Opened>) -> Result<Desk, Refusal> {
    let mut inbox = inbox(process)?;
    let mut names = names(process)?;
    let mut desk = Vec::new();
    let mut lay = |id: i64| {
        let name = names.remove(&id).unwrap_or_default();
        let card = opened.filter(|opened| opened.project == id);
        desked(process, id, name, card.map(|opened| opened.card.as_str()))
    };
    for row in &inbox.inbox {
        desk.push(lay(row.project.id)?);
    }
    let mut store = open(process)?;
    let connection = store.connection();
    if let Some(&Opened { project: id, .. }) = opened
        && !desk.iter().any(|desked| desked.project == id)
        && let Some(project) = project(connection, id)?
    {
        let desked = lay(id)?;
        if !desked.cards.is_empty() {
            inbox.inbox.push(inboxed(project, Waiting::default()));
            desk.push(desked);
        }
    }
    Ok(Desk {
        inbox,
        languages: offered(connection, None)?,
        display: settings::read(connection)?.display(),
        desk,
    })
}

/// Project `id` on the desk, named `name`: what waits for the person's
/// verdict as cards, and the text items and the clashes apart; the card
/// `opened` too, by its key, when it has one.
fn desked(
    process: &Process,
    id: i64,
    name: String,
    opened: Option<&str>,
) -> Result<Desked, Refusal> {
    let mut store = open(process)?;
    let landing = settle(store.connection(), Some(id))?;
    let connection = store.connection();
    let chosen = chosen(connection)?;
    let counted = counted_images(connection, Some(id), &landing)?;
    let flows = declared_flows(connection, id, &landing)?;
    let dealer = Dealer {
        flows: &flows,
        states: states(&counted),
        used: used(connection, id)?,
        chosen: &chosen,
    };
    let mut cards = Vec::new();
    let mut clashes = Vec::new();
    let mut places = dealt(&flows, &counted);
    places.extend(opened.and_then(|card| addressed(&flows, &counted, card)));
    let display = settings::read(connection)?.display();
    for place in places {
        let passes = passes(&flows, &counted, &place);
        match place {
            Place::Flow(at) => cards.extend(dealer.flow(at, passes)?),
            Place::Screen(screen) => cards.push(dealer.screen(&screen, passes)),
            Place::Directory(directory) => cards.push(loose(&directory, &counted, passes)),
            Place::Clash(image) => {
                if let Some(found) = counted.iter().find(|counted| counted.image == image) {
                    clashes.extend(clash(connection, found)?);
                }
            }
        }
    }
    clashes.sort_by(|a, b| a.since.cmp(&b.since).then(a.pic.path.cmp(&b.pic.path)));
    difference::fill(process, |each| difference::cards(&mut cards, each))?;
    Ok(Desked {
        project: id,
        name,
        cards: cards.iter().map(|card| laid(card, display)).collect(),
        texts: text::shown(connection, id, true)?,
        clashes,
        deleted: gone(connection, id, &landing)?.count(),
    })
}

/// An image as the inbox weighs it: at the latest version a batch it
/// counts saw (ADR 0011, ADR 0015).
struct Counted {
    project: i64,
    image: i64,
    path: String,
    /// Its screen and state, as the latest manifest that named it said;
    /// none when none did.
    shows: Option<(String, String)>,
    variant: Variants,
    /// Its versions up to that one, the first first.
    versions: Vec<Version>,
    /// Why it waits, and since when; none when it does not, or when it is
    /// in no language the person chose (ADR 0012).
    waits: Option<(Pending, i64)>,
    /// Whether no review judged its latest version, which its batch found
    /// a clash (ADR 0010), in whatever language.
    clash: bool,
}

/// Each image of `project`, else of every project, the inbox counts, of a
/// project in `landing` only at a version a landed batch saw; one deleted
/// (ADR 0016), or not in the width and the appearance chosen (ADR 0025),
/// left out.
fn counted_images(
    connection: &Connection,
    project: Option<i64>,
    landing: &BTreeSet<i64>,
) -> Result<Vec<Counted>, Refusal> {
    let counted = counted(connection, project, landing)?;
    let mut by_image: BTreeMap<Of, Vec<Version>> = BTreeMap::new();
    for (of, version) in versions_of(connection, None, project)? {
        by_image.entry(of).or_default().push(version);
    }
    let owners: BTreeSet<i64> = by_image.keys().map(|(_, owner, _)| *owner).collect();
    for owner in owners {
        let gone = gone(connection, owner, landing)?;
        by_image.retain(|(image, _, _), _| !gone.images.contains_key(image));
    }
    let mut named = named(connection, project)?;
    let clashed = clashed(connection, project)?;
    let mut all = Vec::new();
    for ((image, owner, path), mut versions) in by_image {
        let Some(&seen) = counted.get(&image) else {
            continue;
        };
        versions.retain(|version| version.seq <= seen);
        let Some(latest) = versions.last() else {
            continue;
        };
        let waits = pending(&versions);
        let (shows, variant) = named.remove(&image).unwrap_or_default();
        all.push(Counted {
            project: owner,
            clash: waits.is_some() && clashed.contains(&(image, latest.seq)),
            image,
            path,
            shows,
            variant,
            versions,
            waits,
        });
    }
    in_chosen(connection, all)
}

/// `counted`, a clash, as the desk shows it: its latest version beside its
/// baseline, with the variant sets the latest batch that found it one
/// recorded; none when it does not wait.
fn clash(connection: &Connection, counted: &Counted) -> Result<Option<Clashing>, Refusal> {
    let (Some((_, since)), Some(shown)) = (counted.waits, shown(counted)) else {
        return Ok(None);
    };
    let (batch, variants, against): (i64, Option<String>, Option<String>) = connection
        .prepare_cached(&format!(
            "SELECT bi.batch, bi.variants, {} FROM batch_images bi
             JOIN versions v ON v.id = bi.version
             WHERE bi.image = ?1 AND v.seq = ?2 AND bi.outcome = 'clash'
             ORDER BY bi.batch DESC LIMIT 1",
            rendered_in("bi.against", "bi.batch")
        ))
        .and_then(|mut statement| {
            let of = params![counted.image, shown.compared.version.seq];
            statement.query_row(of, |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        })
        .map_err(failed)?;
    let set = |key: Option<String>| match key {
        Some(key) => variant_set(&key, batch, &counted.path),
        None => Ok(Variants::new()),
    };
    let clash = Clash {
        against: set(against)?,
        variants: set(variants)?,
    };
    let outcome = Change::Clash;
    let shown = Shown { outcome, ..shown };
    Ok(Some(clashing(&shown, clash, since)))
}

/// Where a picture waiting lies among its project's: on its
/// flow's card, its screen's, its directory's, or apart as a clash.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    Flow(usize),
    Screen(String),
    Directory(String),
    Clash(i64),
}

/// Where `counted` lies among the cards of a project that declares `flows`.
fn place(flows: &[Flow], counted: &Counted) -> Place {
    if counted.clash {
        return Place::Clash(counted.image);
    }
    match &counted.shows {
        Some((screen, state)) => match home(flows, screen, state) {
            Home::Step { flow, .. } | Home::Under { flow, .. } => Place::Flow(flow),
            Home::Screen => Place::Screen(screen.clone()),
        },
        None => Place::Directory(directory(&counted.path).to_owned()),
    }
}

/// The places of a project that declares `flows` where one of `counted`
/// waits, in the desk's order: its cards, flows in the file's, then
/// screens, then directories, by name; then each clash, apart.
fn dealt(flows: &[Flow], counted: &[Counted]) -> BTreeSet<Place> {
    counted
        .iter()
        .filter(|counted| counted.waits.is_some())
        .map(|counted| place(flows, counted))
        .collect()
}

/// The flow's or the screen's card `card` is the key of, where one of
/// `counted` lies, waiting or not. A directory's shows only what waits.
fn addressed(flows: &[Flow], counted: &[Counted], card: &str) -> Option<Place> {
    let mut places = counted.iter().map(|counted| place(flows, counted));
    places.find(|place| match place {
        Place::Flow(at) => (flows.get(*at)).is_some_and(|flow| key("flow", &flow.name) == card),
        Place::Screen(screen) => key("screen", screen) == card,
        Place::Directory(_) | Place::Clash(_) => false,
    })
}

/// What the card at `at` passes once looked through, by state: each of
/// `counted` that lies there whose latest version no review judged, in
/// whatever language.
fn passes(flows: &[Flow], counted: &[Counted], at: &Place) -> Vec<Passes> {
    let mut passes: Vec<Passes> = counted
        .iter()
        .filter(|counted| pending(&counted.versions).is_some() && place(flows, counted) == *at)
        .filter_map(|counted| {
            Some(Passes {
                state: match &counted.shows {
                    Some((screen, state)) => format!("{screen}/{state}"),
                    None => counted.path.clone(),
                },
                image: counted.image,
                version: counted.versions.last()?.seq,
            })
        })
        .collect();
    passes.sort();
    passes
}

/// A screen state's pictures, by screen and state: each of a project's
/// images a manifest named, but a clash not judged, shown apart.
type States<'a> = BTreeMap<(String, String), Vec<&'a Counted>>;

/// The screen states of `counted`.
fn states(counted: &[Counted]) -> States<'_> {
    let mut states = States::new();
    for counted in counted.iter().filter(|counted| !counted.clash) {
        if let Some(shows) = &counted.shows {
            states.entry(shows.clone()).or_default().push(counted);
        }
    }
    states
}

/// What deals a project's cards: its flows, its screen states, how often
/// each variant was rendered, and the languages chosen.
struct Dealer<'a> {
    flows: &'a [Flow],
    states: States<'a>,
    used: BTreeMap<String, u32>,
    chosen: &'a [String],
}

impl Dealer<'_> {
    /// The card of flow `at`: each step with its latest picture, and the
    /// states off its main line under the step they belong to.
    fn flow(&self, at: usize, passes: Vec<Passes>) -> Result<Option<Card>, Refusal> {
        let Some(flow) = self.flows.get(at) else {
            return Ok(None);
        };
        let mut shown = shown_flows(vec![flow.clone()], &self.used, self.chosen, |step| {
            let key = (step.screen.clone(), step.state.clone());
            Ok(match self.states.get(&key) {
                Some(images) => Found::Rendered(self.state(&step.state, images)),
                None => Found::Gap,
            })
        })?;
        let Some(mut shown) = shown.pop() else {
            return Ok(None);
        };
        let commons: Vec<_> = shown.variant.iter().chain(&shown.beside).cloned().collect();
        let mut tally = Tally::default();
        for ((screen, name), images) in &self.states {
            let Home::Under { flow, step } = home(self.flows, screen, name) else {
                continue;
            };
            if flow != at {
                continue;
            }
            let mut state = self.state(name, images);
            show(&mut state, &commons, &self.used, self.chosen);
            tally.add(state.outcome);
            if let Some(step) = shown.steps.get_mut(step) {
                step.others.push(state);
            }
        }
        let mut weighed = Vec::new();
        for (place, step) in shown.steps.iter().enumerate() {
            let key = (step.step.screen.clone(), step.step.state.clone());
            let images = self.states.get(&key).map(Vec::as_slice).unwrap_or_default();
            let own = home(self.flows, &key.0, &key.1)
                == Home::Step {
                    flow: at,
                    step: place,
                };
            if own && !images.is_empty() {
                tally.add(outcome(images));
            }
            weighed.push(weigh(images, own));
        }
        Ok(Some(Card {
            gathers: Gathers::Flow { flow: shown },
            tally,
            cover: cover(&weighed),
            passes,
        }))
    }

    /// The card of `screen`, in no flow: each of its states.
    fn screen(&self, screen: &str, passes: Vec<Passes>) -> Card {
        let mut states = Vec::new();
        let mut tally = Tally::default();
        let mut weighed = Vec::new();
        for ((on, name), images) in &self.states {
            if on != screen {
                continue;
            }
            let state = self.state(name, images);
            tally.add(state.outcome);
            weighed.push(weigh(images, true));
            states.push(state);
        }
        Card {
            gathers: Gathers::Screen {
                screen: Screen {
                    screen: screen.to_owned(),
                    states,
                },
            },
            tally,
            cover: cover(&weighed),
            passes,
        }
    }

    /// The state `name` of `images`, each in its variant, those shown for
    /// it as a state of a batch is shown, and those folded.
    fn state(&self, name: &str, images: &[&Counted]) -> ScreenState {
        let mut variants: Vec<Variant> = images
            .iter()
            .filter_map(|counted| {
                Some(Variant {
                    variant: counted.variant.clone(),
                    shown: shown(counted)?,
                })
            })
            .collect();
        variants.sort_by(|a, b| {
            a.variant
                .cmp(&b.variant)
                .then(a.shown.path.cmp(&b.shown.path))
        });
        let folded = (variants.iter().enumerate())
            .filter(|(_, variant)| folds(&variant.variant, self.chosen))
            .map(|(at, _)| at)
            .collect();
        let mut state = ScreenState {
            state: name.to_owned(),
            outcome: outcome(images),
            representative: 0,
            beside: Vec::new(),
            folded,
            variants,
        };
        show(&mut state, &[], &self.used, self.chosen);
        state
    }
}

/// The card of `directory`: each of `counted` in it no manifest named
/// that waits, by path.
fn loose(directory_name: &str, counted: &[Counted], passes: Vec<Passes>) -> Card {
    let mut images: Vec<(&Counted, Shown)> = counted
        .iter()
        .filter(|counted| counted.shows.is_none() && counted.waits.is_some() && !counted.clash)
        .filter(|counted| directory(&counted.path) == directory_name)
        .filter_map(|counted| Some((counted, shown(counted)?)))
        .collect();
    images.sort_by(|(_, a), (_, b)| a.path.cmp(&b.path));
    let mut tally = Tally::default();
    let weighed: Vec<Weighed> = images
        .iter()
        .map(|(counted, shown)| {
            tally.add(shown.outcome);
            weigh(&[counted], true)
        })
        .collect();
    Card {
        gathers: Gathers::Directory {
            directory: Directory {
                directory: directory_name.to_owned(),
                images: images.into_iter().map(|(_, shown)| shown).collect(),
            },
        },
        tally,
        cover: cover(&weighed),
        passes,
    }
}

/// `counted`'s latest version as a page shows it, beside its baseline,
/// its outcome what it waits for.
fn shown(counted: &Counted) -> Option<Shown> {
    let latest = counted.versions.last()?.clone();
    Some(Shown {
        image: counted.image,
        path: counted.path.clone(),
        outcome: outcome(&[counted]),
        compared: beside(&counted.versions, latest),
    })
}

/// What waits of a state's `images`, as a page marks it: new when each
/// waits new, unchanged when none waits, else changed.
fn outcome(images: &[&Counted]) -> Change {
    let each = images.iter().map(|counted| match counted.waits {
        Some((Pending::New, _)) => Change::New,
        Some(_) => Change::Changed,
        None => Change::Unchanged,
    });
    together(each).unwrap_or(Change::Unchanged)
}

/// A state of `images` as a card weighs it for its cover; when it is not
/// `own`, counted on another card, as waiting for nothing.
fn weigh(images: &[&Counted], own: bool) -> Weighed {
    let mut waits = None;
    for counted in images.iter().filter(|_| own) {
        waits = match (waits, counted.waits) {
            (Some(Pending::Changed), _) | (_, None) => waits,
            (_, Some((Pending::Changed, _))) | (None, Some((_, _))) => {
                counted.waits.map(|(why, _)| why)
            }
            (Some(_), Some(_)) => waits,
        };
    }
    let passed = images.iter().any(|counted| {
        (counted.versions.iter()).any(|version| version.verdict == Some(Verdict::Pass))
    });
    Weighed {
        waits,
        passed,
        pictured: !images.is_empty(),
    }
}

/// The flows of the latest batch of project `project` the inbox counts
/// that declared any, but those deleted (ADR 0016); none when none did.
fn declared_flows(
    connection: &Connection,
    project: i64,
    landing: &BTreeSet<i64>,
) -> Result<Vec<Flow>, Refusal> {
    let batch: Option<i64> = connection
        .query_row(
            "SELECT b.id FROM batches b WHERE b.flows IS NOT NULL AND (b.landed = 1 OR NOT ?2)
             AND EXISTS (SELECT 1 FROM batch_images bi JOIN images i ON i.id = bi.image
                         WHERE bi.batch = b.id AND i.project = ?1)
             ORDER BY b.id DESC LIMIT 1",
            params![project, landing.contains(&project)],
            |row| row.get(0),
        )
        .optional()
        .map_err(failed)?;
    let Some(batch) = batch else {
        return Ok(Vec::new());
    };
    let deleted = gone(connection, project, landing)?.flows;
    Ok(kept(declared(connection, batch)?, &deleted))
}

/// The versions of `project`'s images, else of every project's, a batch
/// found a clash (ADR 0010), each by its image and number.
fn clashed(connection: &Connection, project: Option<i64>) -> Result<BTreeSet<(i64, i64)>, Refusal> {
    let mut statement = connection
        .prepare(
            "SELECT bi.image, v.seq FROM batch_images bi JOIN versions v ON v.id = bi.version
             JOIN images i ON i.id = bi.image
             WHERE bi.outcome = 'clash' AND (?1 IS NULL OR i.project = ?1)",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map([project], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(failed)?;
    rows.collect::<Result<_, _>>().map_err(failed)
}

/// Of `all`, what the person chose to see: those in the width and the
/// appearance chosen (ADR 0025), a state's clashes, shown apart, weighed
/// apart; of these, one in no language chosen (ADR 0012) waits for nothing.
/// A state's pictures are weighed together, the first by variant first.
fn in_chosen(connection: &Connection, mut all: Vec<Counted>) -> Result<Vec<Counted>, Refusal> {
    let chosen = settings::read(connection)?;
    all.sort_by(|a, b| a.variant.cmp(&b.variant).then(a.image.cmp(&b.image)));
    let state = |counted: &Counted| {
        let shows = counted.shows.clone();
        shows.map(|(screen, state)| (counted.project, screen, state))
    };
    let pictures: Vec<_> = (all.iter())
        .map(|counted| {
            (
                state(counted).map(|state| (state, counted.clash)),
                &counted.variant,
            )
        })
        .collect();
    let mut shows = chosen.display().shows(&pictures).into_iter();
    all.retain(|_| shows.next().unwrap_or(true));
    let pictures: Vec<_> = (all.iter())
        .map(|counted| (state(counted), &counted.variant))
        .collect();
    let waits = waiting(&pictures, &chosen.languages);
    for (counted, waits) in all.iter_mut().zip(waits) {
        counted.waits = counted.waits.filter(|_| waits);
    }
    all.sort_by_key(|counted| counted.image);
    Ok(all)
}

/// A picture's variant: each dimension it was rendered in, by name.
pub(crate) type Variants = BTreeMap<String, String>;

/// What an image shows, as [`named`] reads it: its screen and state,
/// none when no manifest named it, and its variant.
pub(crate) type Shows = (Option<(String, String)>, Variants);

/// Of each image of `project`, else of every project, the latest version a
/// batch the inbox counts saw (ADR 0011): every batch of a project not in
/// `landing`, and of one in it each batch landed.
fn counted(
    connection: &Connection,
    project: Option<i64>,
    landing: &BTreeSet<i64>,
) -> Result<BTreeMap<i64, i64>, Refusal> {
    let landing = serde_json::Value::from(landing.iter().copied().collect::<Vec<_>>()).to_string();
    let mut statement = connection
        .prepare(
            "SELECT bi.image, max(v.seq) FROM batch_images bi
             JOIN versions v ON v.id = bi.version JOIN batches b ON b.id = bi.batch
             JOIN images i ON i.id = bi.image
             WHERE (?1 IS NULL OR i.project = ?1)
             AND (b.landed = 1 OR i.project NOT IN (SELECT value FROM json_each(?2)))
             GROUP BY bi.image",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map(params![project, landing], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .map_err(failed)?;
    rows.collect::<Result<_, _>>().map_err(failed)
}

/// What each image of `project`, else of every project, shows, as the
/// latest batch a manifest named it in recorded it (an image is one
/// variant set, ADR 0010): its screen and state, and its variant. An image
/// no manifest named is left out.
pub(crate) fn named(
    connection: &Connection,
    project: Option<i64>,
) -> Result<BTreeMap<i64, Shows>, Refusal> {
    let mut statement = connection
        .prepare(
            "SELECT bi.image, bi.batch, i.path, bi.screen, bi.state, bi.variants
             FROM batch_images bi JOIN images i ON i.id = bi.image
             WHERE (?1 IS NULL OR i.project = ?1) AND bi.variants IS NOT NULL
             AND bi.batch = (SELECT max(seen.batch) FROM batch_images seen
                             WHERE seen.image = bi.image AND seen.variants IS NOT NULL)",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map([project], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, String>(5)?,
            ))
        })
        .map_err(failed)?;
    let mut named = BTreeMap::new();
    for row in rows {
        let (image, batch, path, screen, state, key) = row.map_err(failed)?;
        let variant = variant_set(&key, batch, &path)?;
        named.insert(image, (screen.zip(state), variant));
    }
    Ok(named)
}

/// The reviews agents wait on (ADR 0005), each with its project, the first
/// first.
fn awaited(connection: &Connection) -> Result<Vec<(i64, Awaited)>, Refusal> {
    let mut statement = connection
        .prepare(
            "SELECT DISTINCT i.project, r.id, r.batch, b.created_at
             FROM reviews r JOIN batches b ON b.id = r.batch
             JOIN batch_images bi ON bi.batch = b.id JOIN images i ON i.id = bi.image
             WHERE b.awaited = 1 AND r.submitted_at IS NULL ORDER BY r.id",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                Awaited {
                    review: row.get(1)?,
                    batch: row.get(2)?,
                    since: row.get(3)?,
                },
            ))
        })
        .map_err(failed)?;
    rows.collect::<Result<_, _>>().map_err(failed)
}
