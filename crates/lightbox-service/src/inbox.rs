//! The inbox (ADR 0011), what `lightbox inbox` counts of every project, and
//! the desk, which lays one project dealt into cards (ADR 0017): both worked
//! out from one read of the store, [`gathered`], so they agree.

use std::collections::{BTreeMap, BTreeSet};

use agent_cli_runtime::Refusal;
use lightbox_core::alignment::{Alignment, against, aligned, differs, looked};
use lightbox_core::card::{Home, Weighed, cover, home};
use lightbox_core::deleted::kept;
use lightbox_core::desk::{Clashing, Desk, Desked, News, Switched, clashing, laid, said, switched};
use lightbox_core::language::{folds, waiting};
use lightbox_core::view::{
    Alignments, Awaited, Card, Compared, Directory, Gathers, Inbox, Inboxed, Passes, Pending,
    Pendings, Project, Screen, ScreenState, Shown, Tally, Variant, Version, directory, inbox_page,
    pending,
};
use lightbox_core::{Change, Clash, Flow, Verdict, together};
use rusqlite::{Connection, OptionalExtension, params};

use crate::browse::deleted::gone;
use crate::browse::{
    Found, Of, declared, listed, open, project, show, shown_flows, undelivered, used, versions_of,
};
use crate::landed::settle;
use crate::language::{chosen, offered};
use crate::look::{looks, remarks};
use crate::{Process, difference, failed, now, rendered_in, settings, text, variant_set};

/// What the inbox and the desk are both worked out from, read once: each
/// project's pictures as the person chose to see them, its text items and
/// the reviews awaited.
struct Gathered {
    /// The projects whose batches count once landed (ADR 0015).
    landing: BTreeSet<i64>,
    images: BTreeMap<i64, Vec<Counted>>,
    /// How many text items wait, and since when.
    texts: BTreeMap<i64, (u32, i64)>,
    awaited: BTreeMap<i64, Vec<Awaited>>,
}

/// Reads [`Gathered`] from the store.
fn gathered(process: &Process, connection: &mut Connection) -> Result<Gathered, Refusal> {
    let landing = settle(connection, None)?;
    let mut images: BTreeMap<i64, Vec<Counted>> = BTreeMap::new();
    for counted in counted_images(process, connection, &landing)? {
        images.entry(counted.project).or_default().push(counted);
    }
    let texts = text::waiting(connection)?.into_iter();
    let mut reviews: BTreeMap<i64, Vec<Awaited>> = BTreeMap::new();
    for (id, awaited) in awaited(connection)? {
        reviews.entry(id).or_default().push(awaited);
    }
    Ok(Gathered {
        landing,
        images,
        texts: texts
            .map(|(id, count, first)| (id, (count, first)))
            .collect(),
        awaited: reviews,
    })
}

/// `inbox`: each project with an image waiting for the person's verdict
/// or a review an agent waits on, those an agent waits on first, then the
/// one waiting longest (ADR 0011).
pub fn inbox(process: &Process) -> Result<Inbox, Refusal> {
    let mut store = open(process)?;
    let gathered = gathered(process, store.connection())?;
    let connection = store.connection();
    let mut waiting: BTreeMap<i64, Waiting> = BTreeMap::new();
    for (id, images) in &gathered.images {
        let mut alignment = Alignments::default();
        for image in images.iter().filter(|image| image.counts()) {
            alignment.add(&image.alignment);
        }
        if alignment != Alignments::default() {
            waiting.entry(*id).or_default().alignment = alignment;
        }
        let waits: Vec<(Pending, i64)> = images.iter().filter_map(|image| image.waits).collect();
        if waits.is_empty() {
            continue;
        }
        let flows = declared_flows(connection, *id, &gathered.landing)?;
        let row = waiting.entry(*id).or_default();
        let places = dealt(&flows, images.iter().filter(|image| image.waits.is_some()));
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
    for (id, (count, first)) in gathered.texts {
        let row = waiting.entry(id).or_default();
        row.pending.text = count;
        row.since = Some(row.since.map_or(first, |since| since.min(first)));
    }
    for (id, awaited) in gathered.awaited {
        waiting.entry(id).or_default().awaited = awaited;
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
    alignment: Alignments,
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
        alignment: waiting.alignment,
    }
}

/// `serve`'s first page, the desk (ADR 0021, ADR 0026): project `asked`
/// laid out, the switcher's first when the store holds none such; and every
/// project for the switcher.
pub fn desk(process: &Process, asked: Option<i64>) -> Result<Desk, Refusal> {
    let mut store = open(process)?;
    let mut gathered = gathered(process, store.connection())?;
    let connection = store.connection();
    let projects = (listed(connection)?.into_iter())
        .map(|(project, name)| {
            let mut news = News {
                awaited: gathered.awaited.get(&project.id).map_or(0, |awaited| {
                    u32::try_from(awaited.len()).unwrap_or(u32::MAX)
                }),
                texts: gathered.texts.get(&project.id).map_or(0, |texts| texts.0),
                ..News::default()
            };
            let images = gathered.images.get(&project.id).into_iter().flatten();
            for image in images.filter(|image| image.counts()) {
                news.add(&image.alignment);
            }
            Switched {
                project,
                name,
                news,
            }
        })
        .collect();
    let projects = switched(projects);
    let named = |id: &i64| projects.iter().any(|one| one.project.id == *id);
    let open = (asked.filter(named)).or_else(|| Some(projects.first()?.project.id));
    Ok(Desk {
        languages: offered(connection, open)?,
        display: settings::read(connection)?.display(),
        said: said(),
        open: open
            .map(|id| desked(process, connection, id, &mut gathered))
            .transpose()?,
        projects,
    })
}

/// Project `id` on the desk, of what is `gathered`: its cards, and the text
/// items and the clashes apart.
fn desked(
    process: &Process,
    connection: &Connection,
    id: i64,
    gathered: &mut Gathered,
) -> Result<Desked, Refusal> {
    let landing = &gathered.landing;
    let mut counted = gathered.images.remove(&id).unwrap_or_default();
    difference::fill(process, |each| {
        counted.iter_mut().for_each(|one| each(&mut one.compared));
    })?;
    let chosen = chosen(connection)?;
    let flows = declared_flows(connection, id, landing)?;
    let dealer = Dealer {
        flows: &flows,
        states: states(&counted),
        used: used(connection, id)?,
        chosen: &chosen,
    };
    let mut cards = Vec::new();
    let mut clashes = Vec::new();
    for place in dealt(&flows, &counted) {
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
    let display = settings::read(connection)?.display();
    let stands = (counted.iter())
        .map(|one| (one.image, (one.alignment, one.looked)))
        .collect();
    Ok(Desked {
        project: id,
        awaited: gathered.awaited.remove(&id).unwrap_or_default(),
        undelivered: match project(connection, id)? {
            Some(project) => undelivered(connection, &project)?,
            None => Vec::new(),
        },
        cards: cards
            .iter()
            .map(|card| laid(card, display, &stands))
            .collect(),
        texts: text::shown(connection, id, true)?,
        clashes,
        deleted: gone(connection, id, landing)?.count(),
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
    /// Whether it is in a language the person chose (ADR 0012), or stands
    /// for its state, which has none.
    chosen: bool,
    /// Its latest version beside its baseline ([`against`]).
    compared: Compared,
    /// Its alignment (ADR 0026), and what it is once looked at now.
    alignment: Alignment,
    looked: Alignment,
}

impl Counted {
    /// Whether its alignment counts in its project's.
    fn counts(&self) -> bool {
        self.chosen && !self.clash
    }
}

/// Each image of every project the inbox counts, of a
/// project in `landing` only at a version a landed batch saw; one deleted
/// (ADR 0016), or not in the width and the appearance chosen (ADR 0025),
/// left out.
fn counted_images(
    process: &Process,
    connection: &Connection,
    landing: &BTreeSet<i64>,
) -> Result<Vec<Counted>, Refusal> {
    let counted = counted(connection, landing)?;
    let mut by_image: BTreeMap<Of, Vec<Version>> = BTreeMap::new();
    for (of, version) in versions_of(connection, None, None)? {
        by_image.entry(of).or_default().push(version);
    }
    let owners: BTreeSet<i64> = by_image.keys().map(|(_, owner, _)| *owner).collect();
    for owner in owners {
        let gone = gone(connection, owner, landing)?;
        by_image.retain(|(image, _, _), _| !gone.images.contains_key(image));
    }
    let mut named = named(connection, None)?;
    let clashed = clashed(connection)?;
    let looks = looks(connection)?;
    let mut all = Vec::new();
    for ((image, owner, path), mut versions) in by_image {
        let Some(&(seen, _)) = counted.get(&image) else {
            continue;
        };
        versions.retain(|version| version.seq <= seen);
        let Some(latest) = versions.last().cloned() else {
            continue;
        };
        let waits = pending(&versions);
        let (shows, variant) = named.remove(&image).unwrap_or_default();
        let clash = waits.is_some() && clashed.contains(&(image, latest.seq));
        // A clash is measured against what its batch found at its path.
        let last = looks.get(&image).filter(|_| !clash).map(|(_, seq)| *seq);
        let before = against(&latest, last);
        all.push(Counted {
            project: owner,
            clash,
            chosen: true,
            compared: Compared {
                baseline: (versions.iter().find(|one| Some(one.seq) == before)).cloned(),
                version: latest,
                difference: None,
            },
            alignment: Alignment::default(),
            looked: Alignment::default(),
            image,
            path,
            shows,
            variant,
            versions,
            waits,
        });
    }
    let mut all = in_chosen(connection, all)?;
    // Whether the version last looked at is another than the latest.
    let moved = |one: &Counted| {
        let seq = looks.get(&one.image).map(|(_, seq)| *seq);
        seq.is_some() && seq == one.compared.baseline.as_ref().map(|before| before.seq)
    };
    difference::fill(process, |each| {
        let looked = all.iter_mut().filter(|one| moved(one));
        looked.for_each(|one| each(&mut one.compared));
    })?;
    let remarks = remarks(connection, |image| Some(counted.get(&image)?.1))?;
    let now = now();
    for one in &mut all {
        let look = looks.get(&one.image).map(|(look, _)| look);
        let said = remarks.get(&one.image).map(Vec::as_slice).unwrap_or(&[]);
        one.alignment = aligned(look, said, moved(one) && differs(&one.compared));
        let version = look.map_or(0, |look| look.version);
        one.looked = aligned(Some(&looked(look, one.image, version, now)), said, false);
    }
    Ok(all)
}

/// `counted`, a clash, as the desk shows it: its latest version beside its
/// baseline, with the variant sets the latest batch that found it one
/// recorded; none when it does not wait.
fn clash(connection: &Connection, counted: &Counted) -> Result<Option<Clashing>, Refusal> {
    let Some((_, since)) = counted.waits else {
        return Ok(None);
    };
    let shown = shown(counted);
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
/// lies, in the desk's order: its cards, flows in the file's, then
/// screens, then directories, by name; then each clash, apart.
fn dealt<'a>(flows: &[Flow], counted: impl IntoIterator<Item = &'a Counted>) -> BTreeSet<Place> {
    let counted = counted.into_iter();
    counted.map(|counted| place(flows, counted)).collect()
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
            .map(|counted| Variant {
                variant: counted.variant.clone(),
                shown: shown(counted),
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

/// The card of `directory`: each of `counted` in it no manifest named, by
/// path.
fn loose(directory_name: &str, counted: &[Counted], passes: Vec<Passes>) -> Card {
    let mut images: Vec<(&Counted, Shown)> = counted
        .iter()
        .filter(|counted| counted.shows.is_none() && !counted.clash)
        .filter(|counted| directory(&counted.path) == directory_name)
        .map(|counted| (counted, shown(counted)))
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
fn shown(counted: &Counted) -> Shown {
    Shown {
        image: counted.image,
        path: counted.path.clone(),
        outcome: outcome(&[counted]),
        compared: counted.compared.clone(),
    }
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

/// The versions a batch found a clash (ADR 0010), each by its image and
/// number.
fn clashed(connection: &Connection) -> Result<BTreeSet<(i64, i64)>, Refusal> {
    let mut statement = connection
        .prepare(
            "SELECT bi.image, v.seq FROM batch_images bi JOIN versions v ON v.id = bi.version
             WHERE bi.outcome = 'clash'",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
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
        counted.chosen = waits;
    }
    all.sort_by_key(|counted| counted.image);
    Ok(all)
}

/// A picture's variant: each dimension it was rendered in, by name.
pub(crate) type Variants = BTreeMap<String, String>;

/// What an image shows, as [`named`] reads it: its screen and state,
/// none when no manifest named it, and its variant.
pub(crate) type Shows = (Option<(String, String)>, Variants);

/// Of each image, the latest version a batch the inbox counts saw (ADR
/// 0011), and the latest such batch: every batch of a project not in
/// `landing`, and of one in it each batch landed.
fn counted(
    connection: &Connection,
    landing: &BTreeSet<i64>,
) -> Result<BTreeMap<i64, (i64, i64)>, Refusal> {
    let landing = serde_json::Value::from(landing.iter().copied().collect::<Vec<_>>()).to_string();
    let mut statement = connection
        .prepare(
            "SELECT bi.image, max(v.seq), max(bi.batch) FROM batch_images bi
             JOIN versions v ON v.id = bi.version JOIN batches b ON b.id = bi.batch
             JOIN images i ON i.id = bi.image
             WHERE b.landed = 1 OR i.project NOT IN (SELECT value FROM json_each(?1))
             GROUP BY bi.image",
        )
        .map_err(failed)?;
    let rows = statement
        .query_map([landing], |row| {
            Ok((row.get(0)?, (row.get(1)?, row.get(2)?)))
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
