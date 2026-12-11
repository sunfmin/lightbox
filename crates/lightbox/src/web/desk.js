// The desk (ADR 0021; docs/design.md, Layout): the list web/desk.rs drew,
// and beside it the chosen card's flow and one picture, a project's text
// items, or its clashes, laid here from the view's JSON. Nothing navigates
// away: a card, a step, a state and a variant are each an address, kept in
// the history. A comment is drawn on the picture, and gathered in the
// review column. It runs after page.js, whose helpers and column it uses.
(() => {
  const desk = document.querySelector(".desk");
  const laid = document.getElementById("laid");
  if (!desk || !laid) return;
  const view = JSON.parse(laid.textContent);
  const work = desk.querySelector(".work");
  const list = desk.querySelector(".list");
  // What is shown of every project's pictures: the same buttons in each
  // card's head.
  const switches = work.querySelector(".switches");

  // A project's clashes (ADR 0010) as a card, each a step of one picture;
  // its text items (ADR 0013) as one of no step.
  const set = (variants) => Object.values(variants).join(", ") || say("no variant");
  const clashesOf = ({ clashes = [] }) => ({
    key: "clashes",
    kind: "clashes",
    description: say(
      "Each was rendered in another variant set than the version it is measured against: not a change, two pictures at one path. Give each variant set a path of its own.",
    ),
    steps: clashes.map((clash, at) => ({
      number: at + 1,
      name: clash.path.split("/").at(-1),
      description: say("Rendered {variants}, measured against {against}.", { variants: set(clash.variants), against: set(clash.against) }),
      states: [{ state: "", pictures: [clash] }],
    })),
  });
  const textsOf = ({ texts = [] }) => ({
    key: "texts",
    kind: "texts",
    description: say("Expectations an agent wrote: accept one that holds, ignore one that does not, saying why."),
    steps: [],
    texts,
  });
  // Every card open, in the list's order, with its link there.
  const links = new Map([...list.querySelectorAll("a.listed")].map((link) => [new URL(link.href).searchParams.get("card"), link]));
  const names = new Map(view.projects.map(({ id, name }) => [id, name]));
  const project = view.open && { ...view.open, name: names.get(view.open.project) };
  // The batch shown alone, and the line over the flow that says so; none on
  // the whole project. What every address here begins with.
  const batch = project?.batch;
  const asks = work.querySelector(".asks");
  // Of a batch, `image` is a picture it shows whatever is left out.
  const aimed = batch && new URLSearchParams(location.search).get("image");
  const shows = batch ? { batch: batch.id, ...(batch.all && { all: 1 }), ...(aimed && { image: aimed }) } : { project: project?.project };
  const cards = (project ? [textsOf(project), ...project.cards, clashesOf(project)] : [])
    .map((card) => ({ card, link: links.get(card.key) }))
    .filter(({ link }) => link);
  // Each is called as the list calls it; what is no flow is described in the
  // desk's words, which the view has in English.
  for (const { card, link } of cards) {
    card.name = link.querySelector(".name").textContent;
    if (["screen", "directory"].includes(card.kind)) card.description = say(card.description);
  }
  const apart = ({ kind }) => ["texts", "clashes", "gone"].includes(kind);
  // The text items judged and sent from this page; and how many are left.
  const judged = new Set();
  const unjudged = () => (project.texts ?? []).filter(({ id }) => !judged.has(id)).length;
  const picKey = ({ image, version }) => draftKey({ image, version: version.seq });
  // What `card` holds in its project's draft, in words; empty for nothing.
  const notes = ({ card }) => {
    if (card.kind === "gone") return "";
    const { images, texts } = column.draftOf(project.project);
    const keys = card.steps.flatMap((step) => step.states.flatMap(pictures)).map(picKey);
    const drafted = { images: keys.map((key) => images[key]).filter(Boolean), texts: (card.texts ?? []).map(({ id }) => texts[id]).filter(Boolean) };
    return words({ ...tally(drafted), verdicts: 0 });
  };
  // Whether a changed picture's baseline is shown beside it (B): a mode,
  // off until chosen, kept in this browser (ADR 0023).
  const SIDE_BY_SIDE = "lightbox-desk-side-by-side";
  let sideBySide = kept.get(SIDE_BY_SIDE) ?? false;
  // Where the person is: card, step, state under the step, variant of the
  // state; null on a phone's list.
  let at = null;
  const narrow = matchMedia("(max-width: 719px)");

  const pictures = (state) => [...state.pictures, ...(state.folded ?? [])];
  const here = () => {
    const { card } = cards[at.c];
    const step = card.steps[at.s];
    const state = step?.states[at.x];
    return { card, step, state, pic: state && pictures(state)[at.v] };
  };

  // Where card `c` opens: on the picture that put it in its group.
  const opening = (c) => {
    const { step: s = 0, state: x = 0, picture: v = 0 } = cards[c].card.telling ?? {};
    return { c, s, x, v };
  };
  // The address of `place`, and the place an address names: one of a card
  // alone is where it opens; none when it names no card on the page.
  const address = (place) => {
    if (!place) return project ? `/?${new URLSearchParams(shows)}` : "/";
    const { card } = cards[place.c];
    const query = new URLSearchParams({ ...shows, card: card.key });
    if (card.steps.length) query.set("step", place.s + 1);
    for (const [name, value] of [["state", place.x], ["variant", place.v]]) if (value) query.set(name, value + 1);
    return `/?${query}`;
  };
  const read = () => {
    const query = new URLSearchParams(location.search);
    const here = Object.entries(shows).every(([name, value]) => query.get(name) === String(value));
    const c = cards.findIndex(({ card }) => card.key === query.get("card"));
    if (!here || c < 0) return null;
    if (!query.has("step")) return opening(c);
    const number = (name, count) => Math.min(Math.max((Number(query.get(name)) || 1) - 1, 0), Math.max(count - 1, 0));
    const s = number("step", cards[c].card.steps.length);
    const x = number("state", cards[c].card.steps[s]?.states.length ?? 0);
    const state = cards[c].card.steps[s]?.states[x];
    return { c, s, x, v: number("variant", state ? pictures(state).length : 0) };
  };
  // What the list holds folded and its page does not: what is deleted (ADR
  // 0016), as cards before the clashes, and the text items judged. Each is
  // read once, when it is first unfolded; not read, it says so, and is read
  // when next unfolded.
  const lists = {
    gone: (rows, { cards: all }) => {
      const made = all.map((one) => {
        // A flow's is the desk's words, a picture's the screen it was on.
        const card = one.steps[0]?.number ? { ...one, description: say(one.description) } : one;
        const link = element("a", "listed");
        link.href = `/?${new URLSearchParams({ project: project.project, card: card.key })}`;
        const [pic] = card.steps.flatMap((step) => step.states.flatMap(pictures));
        const told = element("span", pic ? "told whole" : "told none");
        if (pic) told.append(crop(pic.version, top(pic.version)));
        const words = element("span", "words");
        words.append(element("b", "name", card.name), element("span", "counts", card.description));
        link.append(told, words);
        const row = element("li");
        row.append(link);
        rows.append(row);
        return { card: { ...card, kind: "gone" }, link };
      });
      const clashes = cards.findIndex(({ card }) => card.kind === "clashes");
      const c = clashes < 0 ? cards.length : clashes;
      cards.splice(c, 0, ...made);
      if (at?.c >= c) at.c += made.length;
    },
    judged: (rows, { texts: all }) => {
      for (const { title, verdict, note } of all) {
        const row = element("li");
        row.append(element("b", "name", title), element("span", `badge ${verdict}`, verdictSaid[verdict]));
        if (note) row.append(element("p", "note", note));
        rows.append(row);
      }
    },
  };
  // The top of a picture, as wide as its crop shows it whole.
  const top = ({ width }) => ({ shape: "region", x: 0, y: 0, width: (width * 5) / 8, height: (width * 15) / 32 });
  const unfolded = new Map();
  const unfold = (fold) => {
    const name = Object.keys(lists).find((one) => fold.classList.contains(one));
    const rows = fold.querySelector("ol");
    const reading = async () => {
      try {
        const answer = await fetch(fold.dataset.opens);
        if (!answer.ok) throw new Error(answer.status);
        const all = await answer.json();
        rows.replaceChildren();
        lists[name](rows, all);
        mark();
      } catch (error) {
        unfolded.delete(name);
        rows.replaceChildren(element("li", "reason", say("Not read: {why}", { why: error.message })));
      }
    };
    if (!unfolded.has(name)) unfolded.set(name, reading());
    return unfolded.get(name);
  };
  for (const fold of list.querySelectorAll("details[data-opens]")) fold.addEventListener("toggle", () => fold.open && unfold(fold));
  // Once the card the address names, or the place left in the project, can be
  // found: one deleted is read first.
  const ready = async () => {
    const fold = list.querySelector("details.gone");
    const card = (address) => new URL(address, location).searchParams.get("card");
    const wanted = card(location.href) ?? card((project && places.of(project.project)) ?? "/");
    if (!fold || !wanted?.startsWith("gone:")) return;
    await unfold(fold);
    fold.open = true;
  };

  // Where the address leads: the place it names, else the picture, else the
  // first card, the text items only without one; on a phone, the list.
  const start = () => {
    const named = read() ?? (aimed ? find(({ image }) => String(image) === aimed) : null);
    if (named || narrow.matches || !cards.length) return named;
    return opening(Math.max(cards.findIndex(({ card }) => !apart(card)), 0));
  };
  // Where the page opens: an address of no card of the project open is where
  // the person left that project in this browser; a batch has no such place.
  const enter = () => {
    const was = project && !batch && !read() && places.of(project.project);
    if (was) history.replaceState(null, "", was);
    at = start();
    history.replaceState(null, "", address(at));
  };

  // Goes to `place`, kept in the history; a phone shows another card from
  // its top.
  const go = (place) => {
    const another = place?.c !== at?.c;
    at = place;
    // Gone to, a card folded in the list is seen there.
    const fold = another && place && cards[place.c].link.closest("details");
    if (fold) fold.open = true;
    history.pushState(null, "", address(place));
    draw();
    if (another && narrow.matches) scrollTo(0, 0);
  };
  const step = (by) => {
    const { card } = here();
    const s = at.s + by;
    if (s < 0 || s >= card.steps.length) return false;
    go({ c: at.c, s, x: 0, v: 0 });
    return true;
  };
  const state = (by) => {
    const { step } = here();
    const x = at.x + by;
    if (!step || x < 0 || x >= step.states.length) return false;
    go({ ...at, x, v: 0 });
    return true;
  };
  const turn = (by) => {
    const c = at ? at.c + by : 0;
    if (!cards[c]) return false;
    go(opening(c));
    return true;
  };
  const toggle = () => {
    if (apart(here().card)) return false;
    sideBySide = !sideBySide;
    kept.set(SIDE_BY_SIDE, sideBySide);
    draw();
    return true;
  };

  // Whether a picture is a clash, the variants it is measured against beside.
  const clashed = (pic) => pic.against !== undefined;
  // How a picture stands: what the batch shown did to it, else its mark, else
  // its level (ADR 0026); as a dot titled in words. `of` is what it is the
  // dot of.
  const stands = ({ outcome, alignment: { level, mark } }) => outcome ?? mark ?? level;
  const OUTCOMES = { new: say("New"), changed: say("Changed"), unchanged: say("Unchanged"), clash: say("Clash") };
  const dot = (pic, of) => {
    const made = element("span", `dot ${pic ? stands(pic) : "gap"}`);
    const words = !pic ? say("Not drawn") : (OUTCOMES[pic.outcome] ?? say(view.said[stands(pic)]));
    made.title = of ? `${of}: ${words}` : words;
    made.setAttribute("role", "img");
    made.setAttribute("aria-label", words);
    return made;
  };
  // A step's main picture; none when no test draws the step itself.
  const main = (step) => (step.gap ? undefined : step.states[0]?.pictures[0]);
  // The pictures looked at from this page, by image, until the person leaves
  // them: each stands as it did while it is open, so that the look does not
  // take from them what they look at.
  const seen = new Set();
  const settle = (open) => {
    const left = [...seen].filter((image) => image !== open);
    if (!left.length) return;
    for (const { card } of cards)
      for (const pic of card.steps.flatMap((step) => step.states.flatMap(pictures)))
        if (left.includes(pic.image)) {
          Object.assign(pic, { alignment: pic.looked, said: undefined, outline: undefined });
          pasts.delete(picKey(pic));
        }
    for (const image of left) seen.delete(image);
  };
  // What lies behind each picture opened: its versions, and what was said of
  // it. Read once it is, null until it answers; one not read is read when it
  // is next opened.
  const pasts = new Map();
  const behind = async (pic) => {
    const key = picKey(pic);
    if (pasts.has(key)) return;
    pasts.set(key, null);
    try {
      const answer = await fetch(`/api/images/${pic.image}/versions/${pic.version.seq}/past`);
      if (!answer.ok) throw new Error(answer.status);
      pasts.set(key, await answer.json());
    } catch {
      pasts.delete(key);
      return;
    }
    tell();
  };
  // What is laid of it once it is read, in the picture open.
  let tells = [];
  const tell = () => {
    const pic = at && here().pic;
    const past = pic && pasts.get(picKey(pic));
    if (!past) return;
    for (const each of tells) each(past);
    tells = [];
  };
  // The version the person chose to compare the picture open with, in its
  // baseline's place; forgotten once they leave it.
  let chosen = null;
  const against = (pic) => (chosen?.of === picKey(pic) ? chosen.version : pic.baseline);

  // How the steps of `card` stand, in its row of the list.
  const PARTS = {
    flow: (count) => counted(count, "step"),
    screen: (count) => counted(count, "state"),
    directory: (count) => counted(count, "picture"),
  };
  const TOLD = {
    new: (count) => say("{count} new", { count }),
    changed: (count) => say("{count} changed", { count }),
    aligned: (count) => say("{count} aligned", { count }),
  };
  const steps = ({ card, link }) => {
    const pics = card.steps.map(main);
    const told = batch ? ["new", "changed"] : ["aligned"];
    const many = told.map((one) => [pics.filter((pic) => pic && stands(pic) === one).length, one]);
    const said = [PARTS[card.kind](pics.length), ...many.filter(([count]) => count || !batch).map(([count, one]) => TOLD[one](count))];
    const gaps = pics.filter((pic) => !pic).length;
    if (gaps) said.push(say("{count} not drawn", { count: gaps }));
    link.querySelector(".counts").textContent = said.join(say(", "));
    link.querySelector(".pips").replaceChildren(...pics.map((pic, s) => dot(pic, card.steps[s].name)));
  };

  // What the list says: how each card's steps stand; how many text items are
  // left, their row dimmed and ticked with none; the card open marked. No
  // card moves: where looks and comments put it, the next load says.
  const mark = () => {
    cards.forEach((one, c) => {
      const { card, link } = one;
      if (card.kind === "texts") {
        link.querySelector(".many").textContent = unjudged();
        link.classList.toggle("judged", !unjudged());
        link.querySelector(".tick").textContent = unjudged() ? "" : "✓";
      } else if (!apart(card)) steps(one);
      const words = link.querySelector(".words");
      const noted = words.querySelector(".noted") ?? words.appendChild(element("span", "noted"));
      const held = notes(one);
      noted.textContent = held && say("{what} not sent", { what: held });
      if (at?.c === c) link.setAttribute("aria-current", "true");
      else link.removeAttribute("aria-current");
    });
    desk.classList.toggle("flowing", at !== null);
    if (project && !batch) places.keep(project.project, address(at));
  };

  // A version's picture as large as `room`, never larger than its points:
  // its width and height in CSS pixels; then `src` drawn so.
  const fitted = (version, room) => {
    const scale = version.scale || 1;
    const [wide, tall] = [version.width / scale, version.height / scale];
    const by = Math.min(1, room.width / wide, room.height / tall);
    const width = Math.max(1, Math.floor(wide * by));
    const height = Math.max(1, Math.floor(tall * by));
    return { width, height };
  };
  const sized = (src, { width, height }, loading = "eager") => {
    const made = element("img");
    Object.assign(made, { loading, src, alt: "", width, height, decoding: "async" });
    return made;
  };
  const small = (version, size, loading) => sized(smallAt(version, size.width), size, loading);
  // The box a picture changed in, dashed in the pencil, in its own pixels.
  const outline = (pic) => {
    const { width, height } = pic.version;
    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("class", "outline");
    svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
    svg.setAttribute("aria-hidden", "true");
    const rect = document.createElementNS("http://www.w3.org/2000/svg", "rect");
    for (const name of ["x", "y", "width", "height"]) rect.setAttribute(name, pic.outline[name]);
    svg.append(rect);
    return svg;
  };
  // How much a picture changed, as the view says it in English: "2.8%
  // changed".
  const amount = ({ said }) => {
    const [share] = said.match(/[\d.]+%/) ?? [""];
    return element("span", "amount", say(share ? said.replace(share, "{share}") : said, { share }));
  };
  // A picture's alignment: its level, what that rests on, and its mark.
  const level = (pic) => {
    if (!pic) return element("p", "badge gap", say("No test draws this step yet"));
    if (clashed(pic)) return element("p", "badge clash", OUTCOMES.clash);
    if (batch) return outcome(pic);
    const { level: now, mark, looks = 0, comments = 0 } = pic.alignment;
    const made = element("div", `level ${now}`);
    made.append(element("b", "", mark === "acted" ? say("Look again") : say(view.said[now])));
    const rests = [];
    if (looks) rests.push(looks === 1 ? say("looked at once") : say("looked at {looks} times", { looks }));
    if (comments) rests.push(counted(comments, "comment"));
    if (rests.length) made.append(element("span", "rests", rests.join(say(", "))));
    if (mark) {
      const marked = element("span", `mark-said ${mark}`, say(view.said[mark]));
      if (pic.said) marked.append(" ", amount(pic));
      made.append(marked);
    }
    return made;
  };
  // What the batch did to a picture, how much it changed, and, while an agent
  // waits on its review, the verdicts.
  const outcome = (pic) => {
    const made = element("div", "level");
    const said = element("p", `badge ${pic.outcome}`, OUTCOMES[pic.outcome]);
    if (pic.said) said.append(" ", amount(pic));
    made.append(said);
    if (!batch.review) return made;
    const draft = () => column.draftOf(project.project);
    const given = () => draft().images[picKey(pic)]?.verdict ?? null;
    const choose = (verdict) => {
      const one = entry(draft(), described(pic));
      one.verdict = verdict;
      column.changed(draft(), verdict && `verdict ${picKey(pic)}`);
    };
    made.append(verdicts(["pass", "needs_change"], given, choose));
    return made;
  };
  const kbd = (key) => element("kbd", "", key);
  const keyed = (text, key, act, className = "") => {
    const made = button(text);
    made.className = className;
    made.append(kbd(key));
    made.addEventListener("click", act);
    return made;
  };
  // The card's head: whose, its name and description, and what is done
  // with it.
  const head = () => {
    const { card } = here();
    const header = element("header", "head");
    const back = element("a", "back", batch ? say("All of batch #{batch}", { batch: batch.id }) : say("All of {name}", { name: project.name }));
    back.href = address(null);
    back.addEventListener("click", (event) => {
      event.preventDefault();
      go(null);
    });
    const words = element("div", "words");
    words.append(element("h1", "", card.name));
    if (card.description) words.append(element("p", "", card.description));
    const acts = element("div", "acts");
    if (!apart(card)) {
      const mode = keyed(say("Side by side"), "B", toggle);
      mode.setAttribute("aria-pressed", String(sideBySide));
      acts.append(mode);
    }
    acts.append(switches);
    header.append(back, words, acts);
    return header;
  };

  // One of a list to choose from: a button holding `parts`, marked `current`
  // when it is the one chosen.
  const choice = (parts, current, press) => {
    const pressed = button("");
    pressed.append(...parts);
    if (current) pressed.setAttribute("aria-current", current);
    pressed.addEventListener("click", press);
    const item = element("li");
    item.append(pressed);
    return item;
  };

  // The flow's steps as a strip of small pictures, numbered and named.
  const strip = () => {
    const { card } = here();
    const steps = element("ol", "run");
    card.steps.forEach((one, s) => {
      const first = one.states[0]?.pictures[0];
      const frame = element("span", "frame");
      // Clashes may be hundreds: only those in view are read.
      if (first) frame.append(small(first.version, fitted(first.version, { width: 4 * STRIP, height: STRIP }), apart(card) ? "lazy" : "eager"));
      else frame.append(element("span", "gap", say("Not drawn")));
      const caption = element("span", "cap");
      if (!apart(card)) caption.append(dot(main(one)));
      if (one.number) caption.append(element("b", "", `${one.number} `));
      caption.append(one.name);
      steps.append(choice([frame, caption], s === at.s && "step", () => go({ c: at.c, s, x: 0, v: 0 })));
    });
    const nav = element("div", "steps");
    const by = element("div", "by");
    by.append(
      keyed(say("Previous step"), "←", () => step(-1)),
      keyed(say("Next step"), "→", () => step(1)),
      keyed(say("Previous card"), "K", () => turn(-1)),
      keyed(say("Next card"), "J", () => turn(1)),
    );
    nav.append(steps, by);
    return nav;
  };
  const STRIP = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--desk-step")) || 88;

  // What follows the draft on the card open: the picture's marks, the
  // verdicts pressed.
  let follows = [];
  // `offers`, two verdicts, as buttons, the one `now()` gives pressed; a
  // press gives it to `choose`, none when it was pressed already.
  const verdicts = (offers, now, choose) => {
    const made = element("p", "verdicts");
    const buttons = offers.map((verdict) => {
      const one = button(verdictSaid[verdict]);
      one.addEventListener("click", () => choose(now() === verdict ? null : verdict));
      follows.push(() => one.setAttribute("aria-pressed", String(now() === verdict)));
      return one;
    });
    made.append(...buttons);
    return made;
  };
  const since = (seconds) => {
    const made = element("time");
    made.dataset.epoch = seconds;
    return made;
  };
  const linked = (text, href) => {
    const made = element("a", "", text);
    made.href = href;
    return made;
  };

  // Where a clash came from.
  const clash = ({ baseline, version, since: from }) => {
    const made = element("p", "quiet");
    const holds = {
      version: version.seq,
      batch: linked(say("batch #{batch}", { batch: version.batch }), `/?batch=${version.batch}`),
      baseline: baseline?.seq,
      since: since(from),
    };
    made.append(...(baseline ? saying("v{version} from {batch}, against v{baseline}, since {since}", holds) : saying("v{version} from {batch}, since {since}", holds)));
    times(made);
    return made;
  };

  // A thing deleted: whether a test draws its picture still, where it went
  // with a flow alone, and the batches that last had it and dropped it.
  const went = ({ steps, last, dropped }, pic) => {
    const made = element("div", "went");
    const flow = steps[0].number;
    const gone = cards.some(({ card }) => card.key === `gone:${pic?.image}`);
    const said = !pic ? say("No test ever drew it") : gone ? say("No test draws it any more") : say("Drawn still, elsewhere");
    made.append(element("b", "", said));
    for (const [what, { batch, commit, at: when }] of [[flow ? say("Last declared") : say("Last drawn"), last], [say("Dropped"), dropped]]) {
      const line = element("p", "quiet");
      const holds = { what, when: since(when), batch, commit: commit && element("code", "", commit.slice(0, 7)) };
      line.append(...(commit ? saying("{what} {when} by batch #{batch} at {commit}", holds) : saying("{what} {when} by batch #{batch}", holds)));
      made.append(line);
    }
    times(made);
    return made;
  };

  // The project's text items, each read and judged here: accepted, or
  // ignored with a note, as a record in the column.
  const texts = () => {
    const { card } = here();
    const section = element("section", "texts");
    if (!card.texts.length) section.append(element("p", "quiet", say("Nothing waits: what was judged is under its row in the list.")));
    for (const text of card.texts) {
      const draft = () => column.draftOf(project.project);
      const now = () => draft().texts[text.id];
      const write = (field, value) => {
        const one = (draft().texts[text.id] ??= { text: text.id, verdict: null, note: "", title: text.title });
        one[field] = value;
        column.changed(draft(), textKey(text.id));
      };
      const item = element("article", "text-item");
      item.id = `text-${text.id}`;
      const from = element("p", "quiet");
      const by = { who: text.submitter, branch: text.branch ?? say("(detached)"), commit: (text.commit ?? "").slice(0, 7), when: since(text.created_at) };
      from.append(...saying("By {who} on {branch} {commit}, {when}", by));
      if (text.image) {
        const { image, title, seq, batch: made } = text.image;
        const one = { image, version: seq, batch: made };
        const link = linked(`${title} v${seq}`, away(one));
        link.addEventListener("click", (event) => {
          if (event.metaKey || event.ctrlKey || event.shiftKey) return;
          event.preventDefault();
          aim(one, 0);
        });
        from.append(...saying(", about {picture}", { picture: link }));
      }
      item.append(element("h2", "", text.title), from, element("div", "text-body", text.body));
      if (judged.has(text.id)) item.append(element("p", "badge done", say("Judged and sent")));
      else {
        const note = element("input");
        note.placeholder = say("Why: an ignore needs it");
        note.setAttribute("aria-label", say("Why, of “{title}”", { title: text.title }));
        note.addEventListener("input", () => write("note", note.value));
        follows.push(() => {
          if (note !== document.activeElement) note.value = now()?.note ?? "";
        });
        const choose = (verdict) => {
          write("verdict", verdict);
          if (verdict === "ignore") note.focus();
        };
        item.append(verdicts(["accept", "ignore"], () => now()?.verdict ?? null, choose), note);
      }
      section.append(item);
    }
    times(section);
    return section;
  };
  // Whether the text items are open: laid by the page itself, not fitted to
  // the window, so never drawn anew under a note being typed.
  const reading = () => at !== null && cards[at.c].card.kind === "texts";

  // A comment's place on a picture, in percents of its size, numbered as it
  // is beside it.
  const placed = ({ geometry: { shape, x, y, width, height }, text }, version, number) => {
    const made = element("span", `mark ${shape}`, String(number));
    const percent = (part, whole) => `${(part * 100) / whole}%`;
    Object.assign(made.style, { left: percent(x, version.width), top: percent(y, version.height) });
    if (shape === "region") Object.assign(made.style, { width: percent(width, version.width), height: percent(height, version.height) });
    made.title = text;
    return made;
  };
  // The comments on `version` marked on `frame`, its picture.
  const marks = (frame, version) =>
    tells.push(({ said }) =>
      said.forEach((one, at_) => {
        if (one.version === version.seq && one.geometry) frame.append(placed(one, version, said.length - at_));
      }),
    );
  const aged = (seconds) => {
    const made = element("span", "ago");
    made.append(...saying("{time} ago", { time: since(seconds) }));
    return made;
  };
  // What was said of the picture, the latest first, each with its state and
  // the agent's note: open where the person did not look since. Past the
  // first few, the older are folded.
  const RECENT = 3;
  const STATES = { unread: say("Unread"), read: say("Read"), done: say("Done") };
  const remarks = (section, { said }) => {
    if (!said.length) return;
    const entry = (one, at_) => {
      const item = element("li", "remark");
      if (one.geometry) item.append(element("span", "number", String(said.length - at_)));
      const from = element("p", "quiet");
      from.append(...saying("{state} on v{version}, {when}", { state: element("span", `badge ${one.state}`, STATES[one.state]), version: one.version, when: aged(one.submitted_at) }));
      item.append(element("span", "text", one.text || say("Needs change")), from);
      if (one.note) {
        const note = element("details", "noted");
        note.open = one.fresh;
        note.append(element("summary", "", say("What the agent did")), element("p", "", one.note));
        item.append(note);
      }
      return item;
    };
    const entries = said.map(entry);
    const old = entries.filter((_, at_) => at_ >= RECENT && !said[at_].fresh);
    const list = element("ol", "remarks");
    list.append(...entries.filter((one) => !old.includes(one)));
    section.append(element("h3", "", say("What you said of it")), list);
    if (old.length) {
      const fold = element("details", "older");
      const rest = element("ol", "remarks");
      rest.append(...old);
      fold.append(element("summary", "", say("{count} older", { count: old.length })), rest);
      section.append(fold);
    }
    times(section);
  };
  // Its versions, the latest first: one pressed is what this one is compared
  // with.
  const versions = (section, pic, { versions: all }) => {
    if (all.length < 2) return;
    const list = element("ul", "choices versions many");
    for (const version of all) {
      const frame = element("span", "small");
      frame.append(small(version, { width: SMALL, height: Math.round((version.height * SMALL) / version.width) }, "lazy"));
      const words = element("span", "words");
      words.append(element("b", "", `v${version.seq}`), " ", aged(version.created_at));
      const shown = version.seq === pic.version.seq;
      const compared = version.seq === against(pic)?.seq;
      if (shown || compared) words.append(element("span", "is", shown ? say("Shown") : say("Compared with")));
      const item = choice([frame, words], compared, () => {
        chosen = version.seq === pic.baseline?.seq ? null : { of: picKey(pic), version };
        draw();
      });
      item.firstChild.disabled = shown;
      list.append(item);
    }
    section.append(element("h3", "", say("Its versions")), list);
    times(section);
  };
  const SMALL = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--version"));
  // A list longer than its box, scrolled to what is chosen in it.
  const reveal = (list) => {
    const now = list.querySelector("[aria-current]");
    if (now) list.scrollTop = now.offsetTop - (list.clientHeight - now.offsetHeight) / 2;
  };

  // Beside the picture: the step's name, its alignment, its description,
  // what was said of it, its other states, the variants it is also drawn in
  // and its versions.
  const about = () => {
    const { card, step: one, state: shown, pic } = here();
    const side = element("div", "about");
    side.append(element("h2", "", shown && at.x ? shown.state : one.name), card.kind === "gone" ? went(card, pic) : level(pic));
    if (shown?.only) side.append(element("p", "badge other", say("Only in {what}", { what: shown.only.split(", ").map((one) => say(one)).join(say(", ")) })));
    if (before(pic)) side.append(holder());
    if (one.description) side.append(element("p", "", one.description));
    if (card.kind === "clashes") side.append(clash(pic));
    if (pic && card.kind !== "clashes") {
      const said = element("section");
      side.append(said);
      tells.push((past) => remarks(said, past));
    }
    if (one.states.length > 1) {
      side.append(element("h3", "", say("Its states")));
      const states = element("ul", "choices many");
      one.states.forEach((each, x) =>
        states.append(choice([dot(each.pictures[0]), each.state], x === at.x, () => go({ ...at, x, v: 0 }))),
      );
      side.append(states, keyed(say("Previous state"), "↑", () => state(-1), "by"), keyed(say("Next state"), "↓", () => state(1), "by"));
    }
    if (shown && pictures(shown).length > 1) {
      side.append(element("h3", "", say("Also drawn in")));
      const variants = element("ul", "choices");
      const listed = (pics, from, into) =>
        pics.forEach((each, at_) => {
          const v = from + at_;
          into.append(choice([each.variant || each.path], v === at.v, () => go({ ...at, v })));
        });
      listed(shown.pictures, 0, variants);
      side.append(variants);
      if (shown.folded?.length) {
        const fold = element("details", "folded");
        fold.open = at.v >= shown.pictures.length;
        fold.append(element("summary", "", say("{pictures} in other languages", { pictures: counted(shown.folded.length, "picture") })));
        const others = element("ul", "choices");
        listed(shown.folded, shown.pictures.length, others);
        fold.append(others);
        side.append(fold);
      }
    }
    if (pic) {
      if (card.kind !== "clashes") {
        const section = element("section");
        side.append(section);
        tells.push((past) => {
          versions(section, pic, past);
          section.querySelectorAll(".many").forEach(reveal);
        });
      }
      side.append(element("p", "path", pic.path));
      if (card.kind !== "gone") side.append(element("p", "quiet hint", say("Drag across this version to comment on a region, or click it for a point.")));
    }
    return side;
  };

  // Hold to see before (H): while the key or the button is held, what it is
  // compared with in this version's place. Held by a class on the work, which
  // outlives each draw, and let go by the window, wherever the pointer is.
  const before = (pic) => (pic && !clashed(pic) ? against(pic) : null);
  const hold = (held) => work.classList.toggle("holding", held);
  const holder = () => {
    const made = button(say("Hold to see before"));
    made.className = "hold";
    made.append(kbd("H"));
    made.addEventListener("pointerdown", (event) => event.button === 0 && hold(true));
    made.addEventListener("keydown", (event) => HOLDS.includes(event.key) && hold(true));
    // A long press holds it, and opens no menu.
    made.addEventListener("contextmenu", (event) => event.preventDefault());
    return made;
  };
  // The keys that press a button, held on it as H is anywhere.
  const HOLDS = [" ", "Enter"];
  for (const ends of ["pointerup", "pointercancel", "blur"]) addEventListener(ends, () => hold(false));
  addEventListener("keyup", (event) => {
    if (event.key.toLowerCase() === "h" || HOLDS.includes(event.key)) hold(false);
  });

  // The close-up of `pic`'s change, before over now, at most `room` large,
  // where the picture is `shown` CSS pixels wide: none without a box to
  // look at (ADR 0020), or when it would hardly enlarge it. Never past the
  // picture's own pixels, nor wider than it.
  const closeUp = (pic, shown, room) => {
    if (!pic?.outline || before(pic) !== pic.baseline) return null;
    const { outline: box, version } = pic;
    const width = Math.floor(Math.min(CLOSE, room.width, ((room.height - GAP) / 2 - CAPTION) * (4 / 3)));
    const wide = Math.max(width, Math.min(box.width * 1.3, version.width), box.height * 1.3 * (4 / 3));
    if (width / wide < (1.25 * shown) / version.width) return null;
    const close = element("div", "close");
    close.style.width = `${width}px`;
    for (const [name, one] of [[say("Close up, before"), pic.baseline], [say("Close up, now"), version]]) {
      const figure = element("figure");
      figure.append(element("figcaption", "", name), crop(one, { shape: "region", ...box }, { wide, shown: width }));
      close.append(figure);
    }
    return close;
  };
  const CLOSE = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--close-up"));

  // What the commits say changed (ADR 0029) since what `pic` is compared with,
  // over it: the page holds it of its baseline, so that the picture never
  // moves once it is drawn; its past, read by then, of a version chosen.
  const changes = (pic) => {
    const made = element("section", "changes");
    const other = before(pic);
    const since = other === pic?.baseline;
    if (!other || (since && pic.unseen)) return made;
    const fill = (texts) => {
      made.replaceChildren(
        element("h3", "", say("What changed since v{seq}", { seq: other.seq })),
        ...(texts.length ? texts.map((text) => element("p", "", text)) : [element("p", "quiet", say("No agent said what changed."))]),
      );
    };
    if (since) fill(project.changes?.[pic.image] ?? []);
    else {
      const past = pasts.get(picKey(pic));
      if (past) fill(past.changes?.[other.seq] ?? []);
      else tells.push((past) => fill(past.changes?.[other.seq] ?? []));
    }
    return made;
  };

  // The picture: this version as wide as fits, however tall (ADR 0024), the
  // change outlined; side by side, the baseline beside it where the eye sees
  // a change, the version chosen in its place always, as beside a clash. The close-up lies beside them in the
  // room they leave, else in `side`: it takes none of theirs.
  const picture = (room, side) => {
    const { card, step: one, pic } = here();
    const gone = card.kind === "gone";
    const shown = element("div", "view");
    if (!pic) {
      shown.append(element("p", "gap", gone ? say("No test ever drew “{name}”.", { name: one.name }) : say("No test draws “{name}” yet.", { name: one.name })));
      return shown;
    }
    const other = against(pic);
    const two = other && (clashed(pic) || (sideBySide && (other !== pic.baseline || !pic.unseen)));
    const called = other && (other === pic.baseline ? say("Baseline, v{version}", { version: other.seq }) : say("Earlier version, v{version}", { version: other.seq }));
    const columns = two ? 2 : 1;
    const box = { width: (room.width - (columns - 1) * GAP) / columns, height: Infinity };
    const size = fitted(pic.version, box);
    const figure = (version, caption, drawn) => {
      const made = element("figure");
      const taken = drawn && !gone;
      const frame = element("span", taken ? "fit annotate" : "fit");
      frame.append(sized(wholeAt(version), fitted(version, box)));
      if (taken) commentable(frame, pic);
      marks(frame, version);
      const place = element("span", "place");
      const said = element("figcaption", "", caption);
      if (drawn && before(pic)) {
        place.append(was(other, pic.version, size));
        said.dataset.was = called;
      }
      place.append(frame);
      made.append(said, place);
      return made;
    };
    if (two) shown.append(figure(other, called, false));
    const version = { version: pic.version.seq };
    const titled = gone ? say("Its last version, v{version}", version) : say("This version, v{version}", version);
    const named = [titled, pic.variant].filter(Boolean).join(say(", "));
    shown.append(figure(pic.version, named, true));
    const taken = size.width + (two ? fitted(other, box).width + GAP : 0);
    const least = side.clientWidth;
    const spare = room.width - taken - GAP;
    const beside = !narrow.matches && spare >= least;
    const close = closeUp(pic, size.width, { width: beside ? spare : least, height: beside ? room.height : Infinity });
    if (close && beside) shown.append(close);
    else if (close) side.querySelector(".path").before(close);
    return shown;
  };
  // `baseline` laid under `version`, seen while held: at the scale that is
  // drawn at, `size`, whatever the baseline's own size.
  const was = (baseline, version, size) => {
    const by = (size.width * (version.scale || 1)) / version.width / (baseline.scale || 1);
    const same = baseline.width === version.width && baseline.height === version.height && baseline.scale === version.scale;
    const made = sized(wholeAt(baseline), same ? size : { width: Math.round(baseline.width * by), height: Math.round(baseline.height * by) });
    made.className = "was";
    made.decoding = "sync";
    return made;
  };
  // `pic`, of the card open, as a draft keeps it: judged in the batch shown,
  // else in the one that made its version.
  const described = ({ image, path, version: { seq, batch: made, sha256, width, height } }) => ({
    image,
    version: seq,
    batch: batch?.id ?? made,
    path,
    title: flowOf(at),
    sha256,
    width,
    height,
  });
  // This version, commented on in its project's draft: its change
  // outlined, its comments' marks numbered.
  const commentable = (frame, pic) => {
    Object.assign(frame.dataset, { image: pic.image, version: pic.version.seq, width: pic.version.width, height: pic.version.height });
    if (pic.outline && against(pic) === pic.baseline) frame.append(outline(pic));
    follows.push(column.commented(frame, project.project, described(pic)));
  };
  const GAP = 24;
  const CAPTION = 28;

  // A look (ADR 0026): the picture open, loaded, in a window in front and
  // visible for as long as Rust says, without a break. Sent once until a
  // break, at this page's time; whether it counts is the server's to say. A
  // browser driven by automation sends none, and one not sent is let go. Nor
  // is one of a batch alone a look: its versions may be older than the one
  // last looked at, or never land.
  const LOOK = 1000 * Number(work.dataset.look);
  let watched = null;
  const unwatch = () => {
    clearTimeout(watched?.timer);
    watched = null;
  };
  const look = (pic) => {
    const request = { command: "look", image: pic.image, version: pic.version.seq, at: Math.floor(Date.now() / 1000) };
    const headers = { "Content-Type": "application/json" };
    fetch("/api/look", { method: "POST", headers, body: JSON.stringify(request), keepalive: true })
      .then((answer) => answer.ok && seen.add(pic.image))
      .catch(() => {});
  };
  const watch = () => {
    const pic = at && here().pic;
    if (!pic || batch || here().card.kind === "gone" || navigator.webdriver || document.visibilityState !== "visible" || !document.hasFocus()) {
      unwatch();
      return;
    }
    // Drawn again, the same picture is looked at still.
    if (watched?.key === picKey(pic)) return;
    unwatch();
    const image = work.querySelector(".annotate img");
    if (image.complete && image.naturalWidth) watched = { key: picKey(pic), timer: setTimeout(() => look(pic), LOOK) };
    else image.addEventListener("load", watch, { once: true });
  };
  for (const turns of ["focus", "blur"]) addEventListener(turns, watch);
  document.addEventListener("visibilitychange", watch);

  // The card open, drawn in the work's place; the picture drawn last, drawn
  // again, stays scrolled where it was.
  let last = null;
  const draw = () => {
    settle(at && here().pic?.image);
    mark();
    follows = [];
    tells = [];
    const pic = at && here().pic;
    if (chosen && (!pic || chosen.of !== picKey(pic))) chosen = null;
    const again = last === address(at);
    last = address(at);
    if (at === null) {
      work.replaceChildren(...over, switches);
      watch();
      return;
    }
    const from = again && scroller();
    const down = from ? from.scrollTop / from.scrollHeight : null;
    lay();
    if (down !== null) scroller().scrollTop = down * scroller().scrollHeight;
    for (const follow of follows) follow();
    for (const list of work.querySelectorAll(".about .many")) reveal(list);
    tell();
    if (pic && !clashed(pic)) behind(pic);
    watch();
    cards[at.c].link.scrollIntoView({ block: "nearest" });
  };
  const over = asks ? [asks] : [];
  // What scrolls the picture: its stage, or on a phone the page.
  const scroller = () => (narrow.matches ? document.scrollingElement : work.querySelector(".stage, .texts"));
  const lay = () => {
    if (reading()) {
      work.replaceChildren(...over, head(), texts());
      return;
    }
    const stage = element("section", "stage");
    work.replaceChildren(...over, head(), strip(), stage);
    const side = about();
    stage.append(side);
    // Less the room kept for its scrollbar.
    const { clientWidth: wide, clientHeight: tall } = stage;
    const across = narrow.matches ? wide : wide - side.getBoundingClientRect().width - GAP;
    const shown = element("div", "shown");
    const room = { width: Math.max(across - 2 * GAP, 120), height: Math.max(tall - 2 * GAP, 192) };
    shown.append(...(here().card.kind === "gone" ? [] : [changes(here().pic)]), picture(room, side));
    stage.append(shown);
    work.querySelector(".run [aria-current]")?.scrollIntoView({ block: "nearest", inline: "nearest" });
  };

  // Where the first picture that `is` what is looked for lies on the desk;
  // none when no card shows it.
  const find = (is) => {
    for (const [c, { card }] of cards.entries())
      for (const [s, step] of card.steps.entries())
        for (const [x, state] of step.states.entries()) {
          const v = pictures(state).findIndex(is);
          if (v >= 0) return { c, s, x, v };
        }
    return null;
  };
  const holding = (one) => find((pic) => pic.image === one.image && pic.version.seq === one.version);
  // The address of a version no card here shows: its batch, with it.
  const away = (one) => `/?${new URLSearchParams({ batch: one.batch, image: one.image })}`;
  // A card and step, in words.
  const flowOf = (place) => {
    const { card } = cards[place.c];
    return ["flow", "clashes"].includes(card.kind) ? `${card.name}, ${card.steps[place.s].name}` : card.name;
  };
  // Its picture, its comment `number`'s mark focused: here, else in its
  // batch.
  const focus = (mark) => document.getElementById(mark)?.querySelector(".tag").focus();
  const aim = (one, number) => {
    const place = holding(one);
    const mark = `draft-${one.image}-${one.version}-${number}`;
    if (!place) {
      location.href = `${away(one)}#${mark}`;
      return;
    }
    go(place);
    focus(mark);
  };
  // Text item `one` of `draft`, read again; nothing for one not here.
  const reread = (draft, one) => {
    const c = cards.findIndex(({ card }) => project.project === draft.project && card.texts?.some(({ id }) => id === one.text));
    if (c < 0) return;
    go({ c, s: 0, x: 0, v: 0 });
    const item = document.getElementById(`text-${one.text}`);
    item.scrollIntoView({ block: "nearest" });
    item.querySelector("button")?.focus({ preventScroll: true });
  };
  // What a summary alone is of: the batch shown, else the project's newest
  // here.
  const newest = (id) => {
    if (batch && id === project.project) return batch.id;
    const batches = (id === project?.project ? project.cards : [])
      .flatMap((card) => card.steps.flatMap((step) => step.states.flatMap((state) => pictures(state))))
      .map((pic) => pic.version.batch);
    return batches.length ? Math.max(...batches) : null;
  };
  // The review column beside the desk. A draft changed is followed by the
  // list's counts, the card's head and what `follows` it, the picture
  // fitted anew where its room is another; once sent, a text item is judged, and a review an agent waited on is no longer listed.
  const column = reviewing({
    names,
    title: (one) => {
      const place = holding(one);
      return place && flowOf(place);
    },
    aim,
    reread,
    home: newest,
    redraw: (moved) => {
      if (moved && !reading()) {
        draw();
        return;
      }
      mark();
      if (at !== null) work.querySelector(".head")?.replaceWith(head());
      for (const follow of follows) follow();
    },
    sent: ({ sent, images, texts }) => {
      for (const one of images) for (const key of pasts.keys()) if (key.startsWith(`${one.image}:`)) pasts.delete(key);
      for (const one of texts) judged.add(one.text);
      for (const { review } of sent) {
        list.querySelector(`.awaited[data-review="${review}"]`)?.remove();
        if (review === batch?.review) answered();
      }
      draw();
    },
  });

  // The review an agent waits on, submitted from the line over the flow: what
  // is written of its batch, and the summary; with neither, the summary is
  // to be written first.
  asks?.querySelector("button.submit")?.addEventListener("click", () => column.submit(project.project, batch.id));
  // Submitted, no agent waits on it any more.
  const answered = () => {
    delete batch.review;
    asks.querySelector(".badge").replaceWith(element("b", "", asks.dataset.answered));
    asks.querySelector("button.submit").remove();
  };

  // The width or the appearance shown, chosen as `lightbox display`'s Request
  // (ADR 0025): the page is loaded again at the same card, step and state.
  const display = switches.querySelector(".display");
  display.addEventListener("click", async (event) => {
    const chosen = event.target.closest("button");
    if (!chosen || chosen.getAttribute("aria-pressed") === "true") return;
    const request = { command: "display", [chosen.name]: chosen.value };
    await post("/api/display", request, display.querySelector("output"), say("not chosen"), () => {
      if (at) history.replaceState(null, "", address({ ...at, v: 0 }));
      location.reload();
    });
  });
  // The desk's own theme (ADR 0030), turned by the button beside the
  // project's name to the other of what is on the screen, in place.
  const theme = list.querySelector("button.theme");
  if (theme) {
    const root = document.documentElement;
    const system = matchMedia("(prefers-color-scheme: dark)");
    const other = () => ((root.dataset.theme === "system" ? system.matches : root.dataset.theme === "dark") ? "light" : "dark");
    const label = () => {
      const light = other() === "light";
      // As text, never an emoji.
      theme.textContent = light ? "\u2600\ufe0e" : "\u263e\ufe0e";
      theme.title = light ? say("Light desk") : say("Dark desk");
      theme.setAttribute("aria-label", theme.title);
    };
    label();
    system.addEventListener("change", label);
    theme.addEventListener("click", async () => {
      const said = theme.nextElementSibling;
      await post("/api/display", { command: "display", theme: other() }, said, say("not chosen"), (chosen) => {
        said.textContent = "";
        root.dataset.theme = chosen.theme;
        label();
      });
    });
  }
  // The language of the desk's own words (ADR 0031), turned by the button
  // beside it: the page is loaded again where it is, in the other.
  const language = list.querySelector("button.language");
  language?.addEventListener("click", () =>
    post("/api/display", { command: "display", language: language.value }, list.querySelector(".switcher > output"), say("not chosen"), () => location.reload()),
  );
  // The list's links open their card here.
  list.addEventListener("click", (event) => {
    const link = event.target.closest("a.listed");
    if (!link || event.metaKey || event.ctrlKey || event.shiftKey) return;
    event.preventDefault();
    const c = cards.findIndex((one) => one.link === link);
    if (c >= 0) go(opening(c));
  });
  // The project's name opens the switcher, a field and every project: what
  // is typed keeps those it is in the name of, arrows and Enter choose,
  // Escape or a press outside closes. Each is an address.
  const switcher = list.querySelector(".switcher");
  const which = switcher?.querySelector(".which");
  const projects = switcher?.querySelector("#projects");
  const switching = (open) => {
    if (!switcher || projects.hidden === !open) return;
    projects.hidden = !open;
    which.setAttribute("aria-expanded", String(open));
    if (!open) {
      which.focus({ preventScroll: true });
      return;
    }
    field.value = "";
    sift();
    field.focus({ preventScroll: true });
  };
  const field = projects?.querySelector("input");
  const rows = [...(projects?.querySelectorAll("li") ?? [])];
  const offeredRows = () => rows.filter((row) => !row.hidden);
  const choose = (row) => {
    for (const one of rows) one.classList.toggle("at", one === row);
    row?.scrollIntoView({ block: "nearest" });
  };
  const sift = () => {
    const typed = field.value.trim().toLowerCase();
    for (const row of rows) row.hidden = !row.querySelector("b").textContent.toLowerCase().includes(typed);
    const [first] = offeredRows();
    projects.querySelector("p").hidden = Boolean(first);
    choose(first);
  };
  if (switcher) {
    which.addEventListener("click", () => switching(projects.hidden));
    field.addEventListener("input", sift);
    projects.addEventListener("keydown", (event) => {
      if (event.isComposing) return;
      const shown = offeredRows();
      const now = shown.findIndex((row) => row.classList.contains("at"));
      const keys = {
        ArrowDown: () => choose(shown[Math.min(now + 1, shown.length - 1)]),
        ArrowUp: () => choose(shown[Math.max(now - 1, 0)]),
        Enter: () => shown[now]?.querySelector("a").click(),
        Escape: () => switching(false),
      };
      if (!keys[event.key]) return;
      event.preventDefault();
      event.stopPropagation();
      keys[event.key]();
    });
    addEventListener("pointerdown", (event) => {
      if (!projects.hidden && !switcher.contains(event.target)) switching(false);
    });
  }
  // The keys, each named on its button; never while typing or over a dialog.
  addEventListener("keydown", (event) => {
    // macOS says no keyup of a key let go while Command is down.
    if (event.metaKey) hold(false);
    if (event.metaKey || event.ctrlKey || event.altKey || event.isComposing) return;
    if (receipts?.open || (projects && !projects.hidden)) return;
    if (event.target.closest?.("input, textarea, select, [contenteditable]")) return;
    const keys = {
      ArrowLeft: () => at && step(-1),
      ArrowRight: () => at && step(1),
      ArrowUp: () => at && state(-1),
      ArrowDown: () => at && state(1),
      j: () => turn(1),
      k: () => turn(-1),
      b: () => at && toggle(),
      h: () => at && before(here().pic) && (hold(true), true),
      g: () => Boolean(switcher) && (switching(true), true),
    };
    const act = keys[event.key.length === 1 ? event.key.toLowerCase() : event.key];
    if (!act || !act()) return;
    event.preventDefault();
  });
  addEventListener("popstate", async () => {
    await ready();
    at = start();
    draw();
  });
  let resized = 0;
  addEventListener("resize", () => {
    cancelAnimationFrame(resized);
    resized = requestAnimationFrame(() => {
      // A phone's list, or a window that had no size yet, grown wide.
      if (at === null && !narrow.matches) enter();
      if (!reading()) draw();
    });
  });

  const pointed = location.hash.slice(1);
  ready().then(() => {
    enter();
    column.gather();
    draw();
    focus(pointed);
  });
})();
