//! The inbox (ADR 0011), what `lightbox inbox` counts of every project, and
//! the desk, which lays one project dealt into cards (ADR 0017): both worked
//! out from one read of the store, [`gathered`], so they agree.

use std::collections::{BTreeMap, BTreeSet};

use agent_cli_runtime::Refusal;
use lightbox_core::alignment::{against, aligned, differs, looked};
use lightbox_core::card::{Home, home};
use lightbox_core::changed::Look;
use lightbox_core::deleted::{Count, kept};
use lightbox_core::desk::{
    Batched, Clashing, Desk, Desked, Laid, News, Stand, Switched, clashing, laid, narrowed, said,
    switched,
};
use lightbox_core::language::{folds, waiting};
use lightbox_core::view::{
    Alignments, Awaited, Compared, Directory, Gathers, Inbox, Inboxed, Pending, Pendings, Project,
    Screen, ScreenState, Shown, Variant, Version, directory, inbox_page, pending,
};
use lightbox_core::{Change, Clash, Flow};
use rusqlite::{Connection, OptionalExtension, params};

use crate::browse::deleted::gone;
use crate::browse::{
    Found, Of, Pictured, batch_images, declared, listed, open, project, show, shown_flows,
    undelivered, used, versions, versions_of,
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
            alignment.add(&image.stand.alignment);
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

/// What the desk is asked to open.
#[derive(Clone, Copy, Debug)]
pub enum Asked {
    /// A project, whole: the switcher's first for none, or when the store
    /// holds none such.
    Project(Option<i64>),
    /// What batch `id` made new or changed, and with `all` the rest of it.
    Batch { id: i64, all: bool },
}

/// `serve`'s first page, the desk (ADR 0021, ADR 0026): what is `asked`, and
/// every project for the switcher; none for a batch the store does not hold.
pub fn desk(process: &Process, asked: Asked) -> Result<Option<Desk>, Refusal> {
    let mut store = open(process)?;
    let mut gathered = gathered(process, store.connection())?;
    let connection = store.connection();
    let mut projects = Vec::new();
    for (project, name) in listed(connection)? {
        let images = (gathered.images.get(&project.id)).map_or(&[][..], Vec::as_slice);
        let cards = cards(connection, project.id, images, &gathered.landing)?;
        let mut news = News {
            group: cards.first().map(|card| card.group).unwrap_or_default(),
            awaited: gathered.awaited.get(&project.id).map_or(0, |awaited| {
                u32::try_from(awaited.len()).unwrap_or(u32::MAX)
            }),
            texts: gathered.texts.get(&project.id).map_or(0, |texts| texts.0),
            ..News::default()
        };
        for image in images.iter().filter(|image| image.counts()) {
            news.add(&image.stand.alignment);
        }
        projects.push(Switched {
            project,
            name,
            news,
        });
    }
    let projects = switched(projects);
    let open = match asked {
        Asked::Batch { id, all } => match batched(process, connection, id, all, &gathered)? {
            Some(open) => Some(open),
            None => return Ok(None),
        },
        Asked::Project(asked) => {
            let named = |id: &i64| projects.iter().any(|one| one.project.id == *id);
            let id = (asked.filter(named)).or_else(|| Some(projects.first()?.project.id));
            id.map(|id| desked(process, connection, id, &mut gathered))
                .transpose()?
        }
    };
    Ok(Some(Desk {
        languages: offered(connection, open.as_ref().map(|open| open.project))?,
        display: settings::read(connection)?.display(),
        said: said(),
        open,
        projects,
    }))
}

/// Batch `id` on the desk, whose reviews awaited are among what is
/// `gathered`: the pictures it made new or changed, with `all` every one,
/// dealt by the flows it declared, landed or not (ADR 0015), and its clashes.
/// None when the store holds no such batch.
fn batched(
    process: &Process,
    connection: &Connection,
    id: i64,
    all: bool,
    gathered: &Gathered,
) -> Result<Option<Desked>, Refusal> {
    let mut rows = batch_images(connection, id)?;
    let Some(project) = rows.first().map(|row| row.project) else {
        return Ok(None);
    };
    let whole = rows.len();
    let drew = |row: &Pictured| row.outcome != Change::Unchanged;
    let unchanged = whole - rows.iter().filter(|row| drew(row)).count();
    rows.retain(|row| all || drew(row));
    let mut batch = connection
        .query_row(
            "SELECT submitter, branch, commit_sha, created_at FROM batches WHERE id = ?1",
            [id],
            |row| {
                Ok(Batched {
                    id,
                    review: None,
                    submitter: row.get(0)?,
                    branch: row.get(1)?,
                    commit: row.get(2)?,
                    created_at: row.get(3)?,
                    unchanged: u32::try_from(unchanged).unwrap_or(u32::MAX),
                    all,
                })
            },
        )
        .map_err(failed)?;
    let mut waiting = gathered.awaited.get(&project).into_iter().flatten();
    batch.review = waiting.find(|one| one.batch == id).map(|one| one.review);
    let mut counted = Vec::new();
    for row in rows {
        counted.extend(in_batch(connection, &batch, row)?);
    }
    let mut counted = in_chosen(connection, counted)?;
    difference::fill(process, |each| {
        counted.iter_mut().for_each(|one| each(&mut one.compared));
    })?;
    let flows = declared(connection, id)?;
    let cards = deal(
        connection,
        project,
        &counted,
        &flows,
        dealt(&flows, &counted),
    )?;
    Ok(Some(Desked {
        project,
        batch: Some(batch),
        awaited: Vec::new(),
        undelivered: Vec::new(),
        cards: cards.into_iter().map(narrowed).collect(),
        texts: Vec::new(),
        judged: 0,
        clashes: clashes(connection, &counted)?,
        deleted: Count::default(),
    }))
}

/// `row`, a picture of `batch`, beside the version the batch measured it
/// against: none for one it did not change. None when the store holds no
/// such version.
fn in_batch(
    connection: &Connection,
    batch: &Batched,
    row: Pictured,
) -> Result<Option<Counted>, Refusal> {
    let all = versions(connection, row.image)?;
    let Some(version) = all.iter().find(|one| one.seq == row.seq).cloned() else {
        return Ok(None);
    };
    let before = (version.previous).filter(|_| row.outcome != Change::Unchanged);
    let (shows, variant) = match row.shot {
        Some((screen, state, key)) => (
            Some((screen, state)),
            variant_set(&key, batch.id, &row.path)?,
        ),
        None => (None, Variants::new()),
    };
    Ok(Some(Counted {
        project: row.project,
        image: row.image,
        path: row.path,
        shows,
        variant,
        batch: batch.id,
        look: None,
        waits: Some((Pending::New, batch.created_at)),
        clash: row.outcome == Change::Clash,
        chosen: true,
        compared: Compared {
            baseline: all.into_iter().find(|one| Some(one.seq) == before),
            version,
            difference: None,
        },
        stand: Stand {
            outcome: Some(row.outcome),
            ..Stand::default()
        },
    }))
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
    Ok(Desked {
        project: id,
        batch: None,
        awaited: gathered.awaited.remove(&id).unwrap_or_default(),
        undelivered: match project(connection, id)? {
            Some(project) => undelivered(connection, &project)?,
            None => Vec::new(),
        },
        cards: cards(connection, id, &counted, landing)?,
        texts: text::shown(connection, id, true)?,
        judged: text::judged(connection, id)?,
        clashes: clashes(connection, &counted)?,
        deleted: gone(connection, id, landing)?.count(),
    })
}

/// The clashes of `counted`, the first first.
fn clashes(connection: &Connection, counted: &[Counted]) -> Result<Vec<Clashing>, Refusal> {
    let mut clashes = Vec::new();
    for found in counted.iter().filter(|counted| counted.clash) {
        clashes.extend(clash(connection, found)?);
    }
    clashes.sort_by(|a, b| a.since.cmp(&b.since).then(a.pic.path.cmp(&b.pic.path)));
    Ok(clashes)
}

/// The cards of project `id`, whose images are `counted`, in its list's
/// order.
fn cards(
    connection: &Connection,
    id: i64,
    counted: &[Counted],
    landing: &BTreeSet<i64>,
) -> Result<Vec<Laid>, Refusal> {
    let flows = declared_flows(connection, id, landing)?;
    let mut places = dealt(&flows, counted);
    // A flow no test draws yet is in the list too.
    places.extend((0..flows.len()).map(Place::Flow));
    let mut cards = deal(connection, id, counted, &flows, places)?;
    cards.sort_by_key(|card| card.group);
    Ok(cards)
}

/// The cards at `places`, among those of project `id` that `flows` and the
/// images `counted` make.
fn deal(
    connection: &Connection,
    id: i64,
    counted: &[Counted],
    flows: &[Flow],
    places: BTreeSet<Place>,
) -> Result<Vec<Laid>, Refusal> {
    let chosen = chosen(connection)?;
    let dealer = Dealer {
        flows,
        states: states(counted),
        used: used(connection, id)?,
        chosen: &chosen,
    };
    let mut cards = Vec::new();
    for place in places {
        match place {
            Place::Flow(at) => cards.extend(dealer.flow(at)?),
            Place::Screen(screen) => cards.push(dealer.screen(&screen)),
            Place::Directory(directory) => cards.push(loose(&directory, counted)),
            Place::Clash(_) => {}
        }
    }
    let display = settings::read(connection)?.display();
    let stands = (counted.iter()).map(|one| (one.image, one.stand)).collect();
    Ok((cards.iter())
        .map(|card| laid(card, display, &stands))
        .collect())
}

/// An image as the inbox weighs it: at the latest version a batch it
/// counts saw (ADR 0011, ADR 0015); or as one batch saw it ([`in_batch`]).
pub(crate) struct Counted {
    project: i64,
    pub image: i64,
    pub path: String,
    /// Its screen and state, as the latest manifest that named it said;
    /// none when none did.
    pub shows: Option<(String, String)>,
    pub variant: Variants,
    /// The latest batch it counts that drew it.
    batch: i64,
    /// The looks at it, with the number of the version last looked at.
    pub look: Option<(Look, i64)>,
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
    pub compared: Compared,
    /// Its alignment (ADR 0026), and what it is once looked at now.
    pub stand: Stand,
}

impl Counted {
    /// Whether its alignment counts in its project's.
    fn counts(&self) -> bool {
        self.chosen && !self.clash
    }

    /// Whether the version last looked at is another than the latest.
    fn moved(&self) -> bool {
        let seq = self.look.as_ref().map(|(_, seq)| *seq);
        seq.is_some() && seq == self.compared.baseline.as_ref().map(|before| before.seq)
    }

    /// Whether it differs visibly from the version last looked at.
    pub fn changed(&self) -> bool {
        self.moved() && differs(&self.compared)
    }
}

/// Each image of every project the inbox counts ([`drawn`]), one not in the
/// width and the appearance chosen (ADR 0025) left out.
fn counted_images(
    process: &Process,
    connection: &Connection,
    landing: &BTreeSet<i64>,
) -> Result<Vec<Counted>, Refusal> {
    let mut all = in_chosen(connection, drawn(connection, landing, None)?)?;
    difference::fill(process, |each| {
        let moved = all.iter_mut().filter(|one| one.moved());
        moved.for_each(|one| each(&mut one.compared));
    })?;
    weigh(connection, &mut all)?;
    Ok(all)
}

/// The images of `project` that `asked` keeps, by path and by screen and
/// state, whatever the person chose to see: each with its alignment, what
/// changed since they looked measured by now.
pub(crate) fn standing(
    process: &Process,
    connection: &Connection,
    project: i64,
    landing: &BTreeSet<i64>,
    asked: impl Fn(&str, Option<&(String, String)>) -> bool,
) -> Result<Vec<Counted>, Refusal> {
    let mut all = drawn(connection, landing, Some(project))?;
    all.retain(|one| asked(&one.path, one.shows.as_ref()));
    for one in all.iter_mut().filter(|one| one.moved()) {
        difference::measure_now(process, &mut one.compared, None)?;
    }
    weigh(connection, &mut all)?;
    Ok(all)
}

/// Each image of `project`, else of every project, of one in `landing` only
/// at a version a landed batch saw, not weighed yet ([`weigh`]); one deleted
/// (ADR 0016) left out.
fn drawn(
    connection: &Connection,
    landing: &BTreeSet<i64>,
    project: Option<i64>,
) -> Result<Vec<Counted>, Refusal> {
    let counted = counted(connection, landing)?;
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
    let clashed = clashed(connection)?;
    let mut looks = looks(connection)?;
    let mut all = Vec::new();
    for ((image, owner, path), mut versions) in by_image {
        let Some(&(seen, batch)) = counted.get(&image) else {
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
        let look = looks.remove(&image);
        let last = look.as_ref().filter(|_| !clash).map(|(_, seq)| *seq);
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
            stand: Stand::default(),
            image,
            path,
            shows,
            variant,
            batch,
            look,
            waits,
        });
    }
    Ok(all)
}

/// Works out the alignment of each of `all`, as far as what changed since
/// the person looked is measured.
fn weigh(connection: &Connection, all: &mut [Counted]) -> Result<(), Refusal> {
    let landed: BTreeMap<i64, i64> = all.iter().map(|one| (one.image, one.batch)).collect();
    let remarks = remarks(connection, |image| landed.get(&image).copied())?;
    let now = now();
    for one in all {
        let look = one.look.as_ref().map(|(look, _)| look);
        let said = remarks.get(&one.image).map(Vec::as_slice).unwrap_or(&[]);
        one.stand.alignment = aligned(look, said, one.changed());
        let version = look.map_or(0, |look| look.version);
        one.stand.looked = aligned(Some(&looked(look, one.image, version, now)), said, false);
    }
    Ok(())
}

/// `counted`, a clash, as the desk shows it: its latest version beside its
/// baseline, with the variant sets the latest batch that found it one
/// recorded; none when it does not wait.
fn clash(connection: &Connection, counted: &Counted) -> Result<Option<Clashing>, Refusal> {
    let Some((_, since)) = counted.waits else {
        return Ok(None);
    };
    let (batch, variants, against): (i64, Option<String>, Option<String>) = connection
        .prepare_cached(&format!(
            "SELECT bi.batch, bi.variants, {} FROM batch_images bi
             JOIN versions v ON v.id = bi.version
             WHERE bi.image = ?1 AND v.seq = ?2 AND bi.batch <= ?3 AND bi.outcome = 'clash'
             ORDER BY bi.batch DESC LIMIT 1",
            rendered_in("bi.against", "bi.batch")
        ))
        .and_then(|mut statement| {
            let of = params![counted.image, counted.compared.version.seq, counted.batch];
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
    Ok(Some(clashing(&shown(counted), clash, since)))
}

/// Where a picture lies among its project's: on its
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
    fn flow(&self, at: usize) -> Result<Option<Gathers>, Refusal> {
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
        for ((screen, name), images) in &self.states {
            let Home::Under { flow, step } = home(self.flows, screen, name) else {
                continue;
            };
            if flow != at {
                continue;
            }
            let mut state = self.state(name, images);
            show(&mut state, &commons, &self.used, self.chosen);
            if let Some(step) = shown.steps.get_mut(step) {
                step.others.push(state);
            }
        }
        Ok(Some(Gathers::Flow { flow: shown }))
    }

    /// The card of `screen`, in no flow: each of its states.
    fn screen(&self, screen: &str) -> Gathers {
        let mut states = Vec::new();
        for ((on, name), images) in &self.states {
            if on == screen {
                states.push(self.state(name, images));
            }
        }
        Gathers::Screen {
            screen: Screen {
                screen: screen.to_owned(),
                states,
            },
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
            outcome: OUTCOME,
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
fn loose(directory_name: &str, counted: &[Counted]) -> Gathers {
    let mut images: Vec<Shown> = counted
        .iter()
        .filter(|counted| counted.shows.is_none() && !counted.clash)
        .filter(|counted| directory(&counted.path) == directory_name)
        .map(shown)
        .collect();
    images.sort_by(|a, b| a.path.cmp(&b.path));
    Gathers::Directory {
        directory: Directory {
            directory: directory_name.to_owned(),
            images,
        },
    }
}

/// What a batch did to a picture: the desk is of no batch, and says nothing
/// of it.
const OUTCOME: Change = Change::Unchanged;

/// `counted`'s latest version beside its baseline.
fn shown(counted: &Counted) -> Shown {
    Shown {
        image: counted.image,
        path: counted.path.clone(),
        outcome: OUTCOME,
        compared: counted.compared.clone(),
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
pub(crate) fn awaited(connection: &Connection) -> Result<Vec<(i64, Awaited)>, Refusal> {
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
