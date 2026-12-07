// The desk (ADR 0021; docs/design.md, Layout): the list web/desk.rs drew,
// and beside it the chosen card's flow and one picture, a project's text
// items, or its clashes, laid here from the view's JSON. Nothing navigates
// away: a card, a step, a state and a variant are each an address, kept in
// the history. A comment is drawn on
// the picture, and every project's draft gathered in the review column at
// the right while anything is not sent (ADR 0014). It runs after page.js,
// whose helpers it uses.
(() => {
  const desk = document.querySelector(".desk");
  const laid = document.getElementById("laid");
  if (!desk || !laid) return;
  const view = JSON.parse(laid.textContent);
  const work = desk.querySelector(".work");
  const list = desk.querySelector(".list");
  const left = list.querySelector(".left");

  // A project's clashes (ADR 0010) as a card, each a step of one picture;
  // its text items (ADR 0013) as one of no step. Neither is passed in one
  // press, and neither counts among the cards left.
  const set = (variants) => Object.values(variants).join(", ") || "no variant";
  const clashesOf = ({ clashes = [] }) => ({
    key: "clashes",
    kind: "clashes",
    description:
      "Each was rendered in another variant set than the version it is measured against: not a change, two pictures at one path. Give each variant set a path of its own.",
    passes: [],
    steps: clashes.map((clash, at) => ({
      number: at + 1,
      name: clash.path.split("/").at(-1),
      description: `Rendered ${set(clash.variants)}, measured against ${set(clash.against)}.`,
      states: [{ state: "", outcome: clash.outcome, pictures: [clash] }],
    })),
  });
  const textsOf = ({ texts = [] }) => ({
    key: "texts",
    kind: "texts",
    description: "Expectations an agent wrote: accept one that holds, ignore one that does not, saying why.",
    passes: [],
    steps: [],
    texts,
  });
  // Every card, in the list's order, with its project and its link there.
  const named = (search) => {
    const query = new URLSearchParams(search);
    return `${query.get("project")} ${query.get("card")}`;
  };
  const links = new Map([...list.querySelectorAll("a.listed")].map((link) => [named(new URL(link.href).search), link]));
  const cards = view.desk.flatMap((project) =>
    [...project.cards, textsOf(project), clashesOf(project)]
      .map((card) => ({ project, card, link: links.get(`${project.project} ${card.key}`) }))
      .filter(({ link }) => link),
  );
  for (const { card, link } of cards) card.name ??= link.querySelector(".name").textContent;
  const apart = ({ kind }) => kind === "texts" || kind === "clashes";
  // The cards passed on this page: what each press passed, and its review.
  const passed = new Map();
  // The text items and clashes judged and sent from this page, by the key
  // each has here; and how many of a card's are left to judge.
  const judged = new Set();
  const textKey = (id) => `text ${id}`;
  const clashKey = ({ image, version }) => draftKey({ image, version: version.seq });
  const unjudged = ({ card }) =>
    [...(card.texts ?? []).map(({ id }) => textKey(id)), ...card.steps.map((step) => clashKey(step.states[0].pictures[0]))].filter(
      (key) => !judged.has(key),
    ).length;
  // Whether nothing of card `c` waits any more.
  const settled = (c) => passed.has(c) || (apart(cards[c].card) && !unjudged(cards[c]));
  // Every project's draft this browser keeps, by project, each named by
  // its origin where the desk knows it, as its panel names it.
  const origins = new Map(view.inbox.map((row) => [row.id, row.project]));
  const drafts = new Map();
  const draftOf = (project) => {
    if (!drafts.has(project)) {
      const draft = drafted(project, origins.get(project));
      draft.name = origins.get(project) ?? draft.name;
      drafts.set(project, draft);
    }
    return drafts.get(project);
  };
  for (const key of kept.keys()) if (key.startsWith(DRAFT)) draftOf(Number(key.slice(DRAFT.length)));
  // The desk's short name of a draft's project, else its origin.
  const nameOf = (draft) => view.desk.find((one) => one.project === draft.project)?.name ?? draft.name;
  // What `card` holds in its project's draft, in words; empty for nothing.
  const notes = ({ project, card }) => {
    const { images, texts } = draftOf(project.project);
    const keys = card.kind === "clashes" ? card.steps.map((step) => clashKey(step.states[0].pictures[0])) : card.passes.map(draftKey);
    const drafted = { images: keys.map((key) => images[key]).filter(Boolean), texts: (card.texts ?? []).map(({ id }) => texts[id]).filter(Boolean) };
    const { comments, verdicts, texts: agreed } = tally(drafted);
    return words({ comments, verdicts: card.kind === "clashes" ? verdicts : 0, texts: agreed });
  };
  // Whether a press of `card` would leave a picture in the review.
  const holds = ({ project, card }) => {
    const { images } = draftOf(project.project);
    return card.passes.some((pass) => held(images[draftKey(pass)]));
  };
  // Whether a changed picture's baseline is shown beside it (B).
  const BASELINE = "lightbox-desk-baseline";
  let baseline = kept.get(BASELINE) ?? true;
  // Where the person is: card, step, state under the step, variant of the
  // state; null on a phone's list.
  let at = null;
  const narrow = matchMedia("(max-width: 719px)");

  const pictures = (state) => [...state.pictures, ...(state.folded ?? [])];
  const here = () => {
    const { project, card } = cards[at.c];
    const step = card.steps[at.s];
    const state = step?.states[at.x];
    return { project, card, step, state, pic: state && pictures(state)[at.v] };
  };

  // The address of `place`, and the place an address names; none when it
  // names no card on the page.
  const address = (place) => {
    if (!place) return "/";
    const { project, card } = cards[place.c];
    const query = new URLSearchParams({ project: project.project, card: card.key });
    for (const [name, value] of [["step", place.s], ["state", place.x], ["variant", place.v]]) if (value) query.set(name, value + 1);
    return `/?${query}`;
  };
  const read = () => {
    const query = new URLSearchParams(location.search);
    const c = cards.findIndex(({ project, card }) => String(project.project) === query.get("project") && card.key === query.get("card"));
    if (c < 0) return null;
    const number = (name, count) => Math.min(Math.max((Number(query.get(name)) || 1) - 1, 0), Math.max(count - 1, 0));
    const s = number("step", cards[c].card.steps.length);
    const x = number("state", cards[c].card.steps[s]?.states.length ?? 0);
    const state = cards[c].card.steps[s]?.states[x];
    return { c, s, x, v: number("variant", state ? pictures(state).length : 0) };
  };
  // Where the address leads: the place it names; with a project alone, or a
  // card of it no longer here, the project's first; with neither, on a wide
  // window, the first of all. None on a phone, which shows the list, and at
  // a project with no card.
  const asked = () => new URLSearchParams(location.search).get("project");
  const start = () => {
    const place = read();
    if (place || narrow.matches) return place;
    const c = cards.findIndex(({ project }) => [null, String(project.project)].includes(asked()));
    return c < 0 ? null : { c, s: 0, x: 0, v: 0 };
  };
  // The list at the project the address names, when it names no card; one
  // nothing waits in is said so.
  const none = element("p", "none");
  list.querySelector("header").append(none);
  const aside = () => {
    none.replaceChildren();
    if (!asked() || read()) return;
    const section = list.querySelector(`section[data-project="${CSS.escape(asked())}"]`);
    if (section) {
      section.scrollIntoView({ block: "start" });
      return;
    }
    const page = element("a", "", "Its page");
    page.href = `/projects/${encodeURIComponent(asked())}`;
    none.append("Nothing waits in the project you opened. ", page);
  };

  // Goes to `place`, kept in the history; a phone shows another card from
  // its top.
  const go = (place) => {
    const another = place?.c !== at?.c;
    at = place;
    history.pushState(null, "", address(place));
    none.replaceChildren();
    draw();
    if (another && narrow.matches) scrollTo(0, 0);
  };
  const step = (by) => {
    const { card } = here();
    const s = at.s + by;
    if (s >= 0 && s < card.steps.length) go({ c: at.c, s, x: 0, v: 0 });
  };
  const state = (by) => {
    const { step } = here();
    const x = at.x + by;
    if (step && x >= 0 && x < step.states.length) go({ ...at, x, v: 0 });
  };
  // The next card waiting `by` from `from`, settled ones skipped; none past
  // the last.
  const waiting = (from, by) => {
    for (let c = from + by; c >= 0 && c < cards.length; c += by) if (!settled(c)) return c;
    return null;
  };
  const turn = (by) => {
    const c = waiting(at ? at.c : -1, by);
    if (c !== null) go({ c, s: 0, x: 0, v: 0 });
  };
  const toggle = () => {
    baseline = !baseline;
    kept.set(BASELINE, baseline);
    draw();
  };

  // What the list says: how many cards are left, and text items and
  // clashes, each card settled dimmed and ticked, the one open marked.
  const mark = () => {
    const count = cards.filter(({ card }) => !apart(card)).length - passed.size;
    if (left) left.textContent = `${counted(count, "card")} left`;
    cards.forEach((one, c) => {
      const { link } = one;
      link.classList.toggle("passed", settled(c));
      link.querySelector(".tick").textContent = settled(c) ? "✓" : "";
      if (apart(one.card)) link.querySelector(".many").textContent = unjudged(one);
      const words = link.querySelector(".words");
      const noted = words.querySelector(".noted") ?? words.appendChild(element("span", "noted"));
      const held = notes(one);
      noted.textContent = held && `${held} not sent`;
      if (at?.c === c) link.setAttribute("aria-current", "true");
      else link.removeAttribute("aria-current");
    });
    desk.classList.toggle("flowing", at !== null);
  };

  // A version's picture as large as `room`, never larger than its points:
  // its width and height in CSS pixels; then drawn so, scaled down by the
  // server where that is still sharp.
  const fitted = (version, room) => {
    const scale = version.scale || 1;
    const [wide, tall] = [version.width / scale, version.height / scale];
    const by = Math.min(1, room.width / wide, room.height / tall);
    const width = Math.max(1, Math.floor(wide * by));
    const height = Math.max(1, Math.floor(tall * by));
    return { width, height };
  };
  const sized = (version, { width, height }, loading = "eager") => {
    const need = width * Math.min(devicePixelRatio || 1, 2);
    const enough = offered.find((pixels) => pixels >= need && pixels < version.width);
    const src = enough ? `/thumbnails/${version.sha256}/${enough}` : `/blobs/${version.sha256}`;
    const made = element("img");
    Object.assign(made, { loading, src, alt: "", width, height, decoding: "async" });
    return made;
  };
  const img = (version, room, loading) => sized(version, fitted(version, room), loading);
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
  const outcome = (pic, step) => {
    const said = element("p", `badge ${pic ? pic.outcome : "gap"}`);
    if (!pic) said.textContent = "No test draws this step yet";
    else if (pic.outcome === "changed") {
      said.textContent = "Changed";
      if (pic.said) said.append(" ", element("span", "amount", pic.said));
    } else said.textContent = { new: "New", clash: "Clash" }[pic.outcome] ?? "Unchanged";
    return said;
  };
  // Whether `pic` changed only in its bytes, not to the eye (ADR 0020).
  const unseen = (pic) => pic.said === "No visible change";
  const kbd = (key) => element("kbd", "", key);
  const keyed = (text, key, act, className = "") => {
    const made = button(text);
    made.className = className;
    made.append(kbd(key));
    made.addEventListener("click", act);
    return made;
  };
  const what = (card) => (card.kind === "flow" ? "flow" : card.kind === "screen" ? "screen" : "pictures");

  // The card's head: whose, its name and description, and what is done
  // with it.
  const head = () => {
    const { project, card } = here();
    const header = element("header", "head");
    const back = element("a", "back", "All that waits");
    back.href = "/";
    back.addEventListener("click", (event) => {
      event.preventDefault();
      go(null);
    });
    const words = element("div", "words");
    words.append(element("p", "quiet", project.name), element("h1", "", card.name));
    if (card.description) words.append(element("p", "", card.description));
    const acts = element("div", "acts");
    acts.append(keyed("Previous card", "K", () => turn(-1)), keyed("Next card", "J", () => turn(1)));
    if (card.kind !== "texts") acts.append(keyed(baseline ? "Hide the baseline" : "Show the baseline", "B", toggle, "baseline"));
    const done = passed.get(at.c);
    if (apart(card)) {
      // Each is judged on its own.
    } else if (done) {
      const undo = button("Undo");
      undo.addEventListener("click", () => unpass(at.c));
      acts.append(element("span", "badge pass", "Passed"), undo);
    } else {
      // A picture commented on is not passed (ADR 0018): the press passes
      // the rest.
      const noun = card.kind === "directory" ? "these pictures" : `this ${what(card)}`;
      const name = holds(cards[at.c]) ? "Pass the rest" : `Pass ${noun}`;
      acts.append(keyed(name, "P", () => pass(at.c), "pass"));
    }
    header.append(back, words, acts);
    return header;
  };

  // The flow's steps as a strip of small pictures, numbered and named.
  const strip = () => {
    const { card } = here();
    const steps = element("ol", "run");
    card.steps.forEach((one, s) => {
      const item = element("li");
      const pressed = button("");
      if (s === at.s) pressed.setAttribute("aria-current", "step");
      const first = one.states[0]?.pictures[0];
      const frame = element("span", "frame");
      // Clashes may be hundreds: only those in view are read.
      if (first) frame.append(img(first.version, { width: 4 * STRIP, height: STRIP }, card.kind === "clashes" ? "lazy" : "eager"));
      else frame.append(element("span", "gap", "Not drawn"));
      if (first && first.outcome !== "unchanged") frame.append(element("span", `dot ${unseen(first) ? "unseen" : first.outcome}`));
      const caption = element("span", "cap");
      if (one.number) caption.append(element("b", "", `${one.number} `));
      caption.append(one.name);
      pressed.append(frame, caption);
      pressed.addEventListener("click", () => go({ c: at.c, s, x: 0, v: 0 }));
      item.append(pressed);
      steps.append(item);
    });
    const nav = element("div", "steps");
    const by = element("div", "by");
    by.append(keyed("Previous step", "←", () => step(-1)), keyed("Next step", "→", () => step(1)));
    nav.append(steps, by);
    return nav;
  };
  const STRIP = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--desk-step")) || 88;

  // What follows the draft on the card open: the picture's marks, the
  // verdicts pressed.
  let follows = [];
  const verdictSaid = { pass: "Pass", needs_change: "Needs change", accept: "Accept", ignore: "Ignore" };
  // The verdicts `offered` as buttons, the one `now()` gives pressed; a
  // press gives it to `choose`, none when it was pressed already.
  const verdicts = (offered, now, choose) => {
    const made = element("p", "verdicts");
    const buttons = offered.map((verdict) => {
      const one = button(verdictSaid[verdict]);
      one.addEventListener("click", () => choose(now() === verdict ? null : verdict));
      follows.push(() => one.setAttribute("aria-pressed", String(now() === verdict)));
      return one;
    });
    made.append(...buttons);
    return made;
  };
  const sentAlready = () => element("p", "badge done", "Judged and sent");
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

  // A clash's verdict, and where it came from.
  const clash = (project, pic) => {
    const made = element("div", "clash");
    const draft = () => draftOf(project.project);
    const now = () => draft().images[clashKey(pic)]?.verdict ?? null;
    const choose = (verdict) => {
      entry(draft(), pic).verdict = verdict;
      keep(draft());
      changed(verdict && clashKey(pic));
    };
    const from = element("p", "quiet");
    const { baseline: before, version } = pic;
    from.append(`v${version.seq} from `, linked(`batch #${version.batch}`, `/batches/${version.batch}`));
    if (before) from.append(`, against v${before.seq}${before.verdict === "pass" ? ", which you passed" : ""}`);
    from.append(", waiting since ", since(pic.since));
    made.append(judged.has(clashKey(pic)) ? sentAlready() : verdicts(["pass", "needs_change"], now, choose), from);
    times(made);
    return made;
  };

  // The project's text items, each read and judged here: accepted, or
  // ignored with a note, as a record in the column.
  const texts = () => {
    const { project, card } = here();
    const section = element("section", "texts");
    for (const text of card.texts) {
      const draft = () => draftOf(project.project);
      const now = () => draft().texts[text.id];
      const write = (field, value) => {
        const one = (draft().texts[text.id] ??= { text: text.id, verdict: null, note: "", title: text.title });
        one[field] = value;
        keep(draft());
        changed(now() && textKey(text.id));
      };
      const item = element("article", "text-item");
      item.id = `text-${text.id}`;
      const from = element("p", "quiet");
      from.append(`By ${text.submitter} on ${text.branch ?? "(detached)"} ${(text.commit ?? "").slice(0, 7)}, `, since(text.created_at));
      if (text.image) {
        const { image, path, seq } = text.image;
        from.append(", about ", linked(`${path} v${seq}`, `/images/${image}/versions/${seq}`));
      }
      item.append(element("h2", "", text.title), from, element("div", "text-body", text.body));
      if (judged.has(textKey(text.id))) item.append(sentAlready());
      else {
        const note = element("input");
        note.placeholder = "Why: an ignore needs it";
        note.setAttribute("aria-label", `Why, of “${text.title}”`);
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

  // Beside the picture: the step's name, what changed, its description,
  // its other states and the variants it is also drawn in.
  const about = () => {
    const { project, card, step: one, state: shown, pic } = here();
    const side = element("div", "about");
    side.append(element("h2", "", shown && at.x ? shown.state : one.name), outcome(pic, one));
    if (before(pic)) side.append(holder());
    if (one.description) side.append(element("p", "", one.description));
    if (card.kind === "clashes") side.append(clash(project, pic));
    if (one.states.length > 1) {
      side.append(element("h3", "", "Its states"));
      const states = element("ul", "choices");
      one.states.forEach((each, x) => {
        const chosen = button("");
        chosen.append(element("span", `badge ${each.outcome}`, each.state));
        if (x === at.x) chosen.setAttribute("aria-current", "true");
        chosen.addEventListener("click", () => go({ ...at, x, v: 0 }));
        const item = element("li");
        item.append(chosen);
        states.append(item);
      });
      side.append(states, keyed("Previous state", "↑", () => state(-1), "by"), keyed("Next state", "↓", () => state(1), "by"));
    }
    if (shown && pictures(shown).length > 1) {
      side.append(element("h3", "", "Also drawn in"));
      const variants = element("ul", "choices");
      const listed = (pics, from, into) =>
        pics.forEach((each, at_) => {
          const v = from + at_;
          const chosen = button(each.variant || each.path);
          if (v === at.v) chosen.setAttribute("aria-current", "true");
          chosen.addEventListener("click", () => go({ ...at, v }));
          const item = element("li");
          item.append(chosen);
          into.append(item);
        });
      listed(shown.pictures, 0, variants);
      side.append(variants);
      if (shown.folded?.length) {
        const fold = element("details", "folded");
        fold.open = at.v >= shown.pictures.length;
        fold.append(element("summary", "", `${counted(shown.folded.length, "picture")} in other languages`));
        const others = element("ul", "choices");
        listed(shown.folded, shown.pictures.length, others);
        fold.append(others);
        side.append(fold);
      }
    }
    if (pic) {
      const page = element("a", "", "Its page, every version and the overlay");
      page.href = `/images/${pic.image}/versions/${pic.version.seq}`;
      side.append(element("p", "path", pic.path), page);
      side.append(element("p", "quiet hint", "Drag across this version to comment on a region, or click it for a point."));
    }
    return side;
  };

  // Hold to see before (H): while the key or the button is held, the
  // baseline in this version's place. Held by a class on the work, which
  // outlives each draw, and let go by the window, wherever the pointer is.
  const before = (pic) => (pic?.outcome === "changed" ? pic.baseline : null);
  const hold = (held) => work.classList.toggle("holding", held);
  const holder = () => {
    const made = button("Hold to see before");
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
    if (!pic?.outline || !before(pic)) return null;
    const { outline: box, version } = pic;
    const width = Math.floor(Math.min(CLOSE, room.width, ((room.height - GAP) / 2 - CAPTION) * (4 / 3)));
    const wide = Math.max(width, Math.min(box.width * 1.3, version.width), box.height * 1.3 * (4 / 3));
    if (width / wide < (1.25 * shown) / version.width) return null;
    const close = element("div", "close");
    close.style.width = `${width}px`;
    for (const [name, one] of [["before", pic.baseline], ["now", version]]) {
      const figure = element("figure");
      figure.append(element("figcaption", "", `Close up, ${name}`), crop(one, { shape: "region", ...box }, { wide, shown: width }));
      close.append(figure);
    }
    return close;
  };
  const CLOSE = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--close-up"));

  // The picture: the baseline and this version side by side, as large as
  // fit, the change outlined, a clash's two pictures too; new, unchanged to
  // the eye, or the baseline hidden, this version alone. The close-up lies
  // beside them in the room they leave, else in `side`: it takes none of
  // theirs.
  const picture = (room, side) => {
    const { step: one, pic } = here();
    const shown = element("div", "view");
    if (!pic) {
      shown.append(element("p", "gap", `No test draws “${one.name}” yet.`));
      return shown;
    }
    const two = baseline && pic.baseline && ["changed", "clash"].includes(pic.outcome) && !unseen(pic);
    const columns = two ? 2 : 1;
    const box = { width: (room.width - (columns - 1) * GAP) / columns, height: room.height - CAPTION };
    const size = fitted(pic.version, box);
    const figure = (version, caption, drawn) => {
      const made = element("figure");
      const frame = element("span", drawn ? "fit annotate" : "fit");
      frame.append(img(version, box));
      if (drawn) commentable(frame, pic);
      const place = element("span", "place");
      const said = element("figcaption", "", caption);
      if (drawn && before(pic)) {
        place.append(was(pic, size));
        said.dataset.was = `Baseline, v${pic.baseline.seq}`;
      }
      place.append(frame);
      made.append(said, place);
      return made;
    };
    if (two) shown.append(figure(pic.baseline, `Baseline, v${pic.baseline.seq}`, false));
    const named = `${two ? "This version" : "This version alone"}, v${pic.version.seq}${pic.variant ? `, ${pic.variant}` : ""}`;
    shown.append(figure(pic.version, named, true));
    const taken = size.width + (two ? fitted(pic.baseline, box).width + GAP : 0);
    const least = side.clientWidth;
    const spare = room.width - taken - GAP;
    const beside = !narrow.matches && spare >= least;
    const close = closeUp(pic, size.width, { width: beside ? spare : least, height: beside ? room.height : Infinity });
    if (close && beside) shown.append(close);
    else if (close) side.querySelector(".path").before(close);
    return shown;
  };
  // The baseline laid under this version, seen while held: at the scale
  // this version is drawn at, `size`, whatever the baseline's own size.
  const was = ({ baseline, version }, size) => {
    const by = (size.width * (version.scale || 1)) / version.width / (baseline.scale || 1);
    const same = baseline.width === version.width && baseline.height === version.height && baseline.scale === version.scale;
    const made = sized(baseline, same ? size : { width: Math.round(baseline.width * by), height: Math.round(baseline.height * by) });
    made.className = "was";
    made.decoding = "sync";
    return made;
  };
  // `pic`'s entry in `draft`, made when it has none.
  const entry = (draft, { image, path, version }) =>
    (draft.images[draftKey({ image, version: version.seq })] ??= {
      image,
      version: version.seq,
      verdict: null,
      comments: [],
      batch: version.batch,
      path,
      sha256: version.sha256,
      width: version.width,
      height: version.height,
    });
  // This version, commented on in its project's draft: its change
  // outlined, its comments' marks numbered.
  const commentable = (frame, pic) => {
    const { project } = here();
    Object.assign(frame.dataset, { image: pic.image, version: pic.version.seq, width: pic.version.width, height: pic.version.height });
    if (pic.outline) frame.append(outline(pic));
    const draft = () => draftOf(project.project);
    const marks = annotate(frame, {
      comments: () => draft().images[draftKey({ image: pic.image, version: pic.version.seq })]?.comments ?? [],
      add: (comment) => entry(draft(), pic).comments.push(comment),
      saved: (number) => {
        keep(draft());
        changed(number && `${draftKey({ image: pic.image, version: pic.version.seq })} ${number}`);
      },
    });
    follows.push(marks);
  };
  const GAP = 24;
  const CAPTION = 28;

  // The status of the last press, kept across draws.
  const status = element("div", "said");
  status.setAttribute("role", "status");

  // The card open, drawn in the work's place.
  const draw = () => {
    mark();
    follows = [];
    if (at === null) {
      work.replaceChildren();
      return;
    }
    lay();
    for (const follow of follows) follow();
    cards[at.c].link.scrollIntoView({ block: "nearest" });
  };
  const lay = () => {
    if (reading()) {
      work.replaceChildren(status, head(), texts());
      return;
    }
    const stage = element("section", "stage");
    work.replaceChildren(status, head(), strip(), stage);
    const side = about();
    stage.append(side);
    const room = stage.getBoundingClientRect();
    const across = narrow.matches ? room.width : room.width - side.getBoundingClientRect().width - GAP;
    const tall = narrow.matches ? innerHeight * 0.8 : Math.max(room.height, 240);
    stage.append(picture({ width: Math.max(across - 2 * GAP, 120), height: Math.max(tall - 2 * GAP, 160) }, side));
    work.querySelector(".run [aria-current]")?.scrollIntoView({ block: "nearest", inline: "nearest" });
  };

  // A card passed (ADR 0018), then on to the next card waiting.
  const pass = async (c) => {
    if (passed.has(c) || apart(cards[c].card)) return;
    const { project, card } = cards[c];
    const draft = draftOf(project.project);
    const said = element("p");
    status.replaceChildren(said);
    const done = await pressPass(draft, card.passes, card.name, said);
    if (!done) return;
    keep(draft);
    gather();
    passed.set(c, done);
    const { states, held, review } = done;
    said.append(element("b", "", card.name), `: ${counted(states.size, card.kind === "directory" ? "picture" : "state")} passed`);
    if (held.length) said.append(`; ${counted(held.length, "picture")} in your review, to submit as needs change`);
    if (review !== null) {
      const undo = button("Undo");
      undo.addEventListener("click", () => unpass(c));
      said.append(" ", undo);
    }
    const next = waiting(c, 1) ?? waiting(c, -1);
    if (next === null) {
      draw();
      status.append(element("p", "", "Nothing else waits on this desk."));
    } else go({ c: next, s: 0, x: 0, v: 0 });
    // Enter takes it back at once; the other keys go on as before.
    status.querySelector("button")?.focus({ preventScroll: true });
  };
  // A press undone: what it passed waits again, and the card is open.
  const unpass = async (c) => {
    const done = passed.get(c);
    if (!done || done.review === null) return;
    const said = element("p");
    status.replaceChildren(said);
    const draft = draftOf(cards[c].project.project);
    if (!(await undoPass(draft, done, said))) return;
    keep(draft);
    gather();
    passed.delete(c);
    status.replaceChildren();
    go({ c, s: 0, x: 0, v: 0 });
  };

  // The review column (ADR 0014): there only while a draft holds
  // anything, every project's by project. Each comment a record, its crop
  // numbered as its mark, its words and flow, a way back to its picture
  // and a way to remove it; a verdict given on another page, and a text
  // item judged, a record too. A project's summary folded behind "Add a
  // summary"; one button, always in view, sends it all.
  const column = element("aside", "column");
  column.setAttribute("aria-label", "Your review");
  column.hidden = true;
  desk.append(column);
  const records = element("div", "records");
  const sendButton = button("Send");
  sendButton.className = "submit";
  const sent = element("output", "said");
  const foot = element("footer");
  foot.append(sendButton, sent);
  const heading = element("h2");
  column.append(element("header"), records, foot);
  column.firstChild.append(heading);
  // Why each project's last send failed, said under it until it is sent.
  const failed = new Map();
  const holding = () => [...drafts.values()].filter((draft) => tally(draft).total || draft.summary.trim());

  // Where a version of `one` lies on the desk; none when no card shows it.
  const find = (one) => {
    for (const [c, { card }] of cards.entries())
      for (const [s, step] of card.steps.entries())
        for (const [x, state] of step.states.entries()) {
          const v = pictures(state).findIndex((pic) => pic.image === one.image && pic.version.seq === one.version);
          if (v >= 0) return { c, s, x, v };
        }
    return null;
  };
  // Its card and step, in words.
  const flowOf = (place) => {
    const { card } = cards[place.c];
    return ["flow", "clashes"].includes(card.kind) ? `${card.name}, ${card.steps[place.s].name}` : card.name;
  };
  // Its picture, its comment `number`'s mark focused: on the desk, else
  // on its comparison page.
  const aim = (one, number) => {
    const place = find(one);
    if (!place) {
      location.href = `/images/${one.image}/versions/${one.version}?batch=${one.batch}${number ? `#draft-${number}` : ""}`;
      return;
    }
    go(place);
    document.getElementById(`draft-${one.image}-${one.version}-${number}`)?.querySelector(".tag").focus();
  };
  const remover = (act) => {
    const made = button("Remove");
    made.addEventListener("click", act);
    return made;
  };
  // A record: what is shown of it, its words, and where it is.
  const record = (shown, said, one, removed) => {
    const made = element("li", "record");
    const place = one.image ? find(one) : null;
    const where = element("p", "quiet flow", place ? flowOf(place) : (one.path ?? ""));
    const actions = element("p", "actions");
    actions.append(remover(removed));
    made.append(shown, said, where, actions);
    return made;
  };
  // Text item `one` of `draft`, read again; nothing for one not here.
  const reread = (draft, one) => {
    const c = cards.findIndex(({ project, card }) => project.project === draft.project && card.texts?.some(({ id }) => id === one.text));
    if (c < 0) return;
    go({ c, s: 0, x: 0, v: 0 });
    const item = document.getElementById(`text-${one.text}`);
    item.scrollIntoView({ block: "nearest" });
    item.querySelector("button")?.focus({ preventScroll: true });
  };
  const drafting = (draft) => {
    const save = () => {
      keep(draft);
      changed();
    };
    const section = element("section", "drafted");
    section.dataset.project = draft.project;
    const title = element("h3");
    title.append(linked(nameOf(draft), `/projects/${draft.project}`));
    section.append(title);
    for (const why of failed.get(draft.project) ?? []) section.append(element("p", "reason", `Not sent: ${why}`));
    const list = element("ol");
    for (const one of Object.values(draft.images)) {
      one.comments.forEach((comment, index) => {
        const number = index + 1;
        const back = button("");
        back.className = "go";
        back.setAttribute("aria-label", `Go to comment +${number} on ${one.path}`);
        back.append(crop(one, comment.geometry), element("span", "number", `+${number}`));
        back.addEventListener("click", () => aim(one, number));
        const made = record(back, element("p", "words", comment.text), one, () => {
          one.comments.splice(index, 1);
          save();
        });
        made.dataset.record = `${draftKey(one)} ${number}`;
        list.append(made);
      });
      if (!one.comments.length && one.verdict) {
        const back = button("");
        back.className = "go";
        back.setAttribute("aria-label", `Go to ${one.path}`);
        back.append(crop(one, null));
        back.addEventListener("click", () => aim(one, 0));
        const said = element("p", "words");
        said.append(element("span", `badge ${one.verdict}`, verdictSaid[one.verdict]));
        const made = record(back, said, one, () => {
          one.verdict = null;
          save();
        });
        made.dataset.record = draftKey(one);
        list.append(made);
      }
    }
    for (const one of Object.values(draft.texts)) {
      const said = element("p", "words");
      if (one.verdict) said.append(element("span", `badge ${one.verdict}`, verdictSaid[one.verdict]), " ");
      said.append(one.note);
      if (one.verdict === "ignore" && !one.note.trim()) said.append(element("span", "reason", "Say why: an ignore needs it"));
      const back = button(one.title ?? `text item #${one.text}`);
      back.className = "go";
      back.addEventListener("click", () => reread(draft, one));
      const made = record(back, said, {}, () => {
        delete draft.texts[one.text];
        save();
      });
      made.classList.add("text");
      made.dataset.record = textKey(one.text);
      list.append(made);
    }
    section.append(list);
    const fold = element("details", "summary");
    fold.open = Boolean(draft.summary.trim());
    const field = element("textarea");
    Object.assign(field, { rows: 3, value: draft.summary, placeholder: `What ${nameOf(draft)} should know of it all` });
    field.setAttribute("aria-label", `${nameOf(draft)}'s summary`);
    field.addEventListener("input", () => {
      draft.summary = field.value;
      keep(draft);
      counts();
    });
    fold.append(element("summary", "", "Add a summary"), field);
    section.append(fold);
    return section;
  };
  // What is not sent, counted on the heading and the button.
  const counts = () => {
    const all = holding().map(tally);
    const total = { comments: 0, verdicts: 0, texts: 0 };
    for (const one of all) for (const name of Object.keys(total)) total[name] += one[name];
    const said = words(total) || "the summaries";
    heading.textContent = `${said[0].toUpperCase()}${said.slice(1)}, not sent yet`;
    sendButton.textContent = `Send ${said}`;
  };
  // The column drawn anew; `fresh`, the record just saved, marked and in
  // view. Whether it was there or not before, the picture is fitted anew.
  const gather = (fresh = null) => {
    const shown = holding();
    const was = !column.hidden;
    column.hidden = !shown.length;
    desk.classList.toggle("noting", shown.length > 0);
    records.replaceChildren(...shown.map(drafting));
    if (shown.length) counts();
    const saved = fresh && records.querySelector(`[data-record="${fresh}"]`);
    if (saved) {
      saved.classList.add("fresh");
      saved.scrollIntoView({ block: "nearest" });
    }
    return was !== shown.length > 0;
  };
  // A draft changed: the column, the list's counts, the card's head and
  // what `follows` it.
  const changed = (fresh = null) => {
    if (gather(fresh) && !reading()) draw();
    else {
      mark();
      if (at !== null) work.querySelector(".head")?.replaceWith(head());
      for (const follow of follows) follow();
    }
  };

  // Every draft sent (`sendDraft`), a comment meaning needs change: the
  // desk gives a verdict only on a clash. A summary alone goes to the
  // project's newest batch waiting here. What one project fails to send
  // stays, with why; the receipts of what was sent open over the desk, and
  // a review an agent waited on is no longer listed.
  const newest = (project) => {
    const batches = view.desk
      .filter((one) => one.project === project)
      .flatMap((one) => one.cards.flatMap((card) => card.steps.flatMap((step) => step.states.flatMap((state) => pictures(state)))))
      .map((pic) => pic.version.batch);
    return batches.length ? Math.max(...batches) : null;
  };
  sendButton.addEventListener("click", async () => {
    sendButton.disabled = true;
    sent.textContent = "Sending…";
    const reviews = [];
    const unsent = [];
    failed.clear();
    for (const draft of holding()) {
      for (const one of Object.values(draft.images)) if (one.comments.length && !one.verdict) one.verdict = "needs_change";
      const done = await sendDraft(draft, newest(draft.project));
      reviews.push(...done.sent.map(({ review }) => review));
      for (const one of done.images) judged.add(draftKey(one));
      for (const one of done.texts) judged.add(textKey(one.text));
      unsent.push(...done.unsent.map((one) => ({ ...one, what: `${one.what} of ${nameOf(draft)}` })));
      if (done.unsent.length) failed.set(draft.project, done.unsent.map(({ why }) => why));
    }
    sendButton.disabled = false;
    sent.textContent = unsent.length ? `${counted(unsent.length, "review")} not sent, still here.` : "";
    for (const review of reviews) list.querySelector(`.awaited[data-review="${review}"]`)?.remove();
    gather();
    draw();
    if (reviews.length) await showReceipts(reviews, unsent.map(notSent));
  });
  // A draft changed in another tab of this browser: taken as it is now.
  addEventListener("storage", (event) => {
    if (!event.key?.startsWith(DRAFT)) return;
    const project = Number(event.key.slice(DRAFT.length));
    drafts.delete(project);
    draftOf(project);
    changed();
  });

  // The list's links open their card here.
  list.addEventListener("click", (event) => {
    const link = event.target.closest("a.listed");
    if (!link || event.metaKey || event.ctrlKey || event.shiftKey) return;
    event.preventDefault();
    const c = cards.findIndex((one) => one.link === link);
    if (c >= 0) go({ c, s: 0, x: 0, v: 0 });
  });
  // The keys, each named on its button; never while typing.
  addEventListener("keydown", (event) => {
    // macOS says no keyup of a key let go while Command is down.
    if (event.metaKey) hold(false);
    if (event.metaKey || event.ctrlKey || event.altKey || event.isComposing) return;
    if (event.target.closest?.("input, textarea, select, [contenteditable]")) return;
    const keys = {
      ArrowLeft: () => at && step(-1),
      ArrowRight: () => at && step(1),
      ArrowUp: () => at && state(-1),
      ArrowDown: () => at && state(1),
      j: () => turn(1),
      k: () => turn(-1),
      p: () => at && pass(at.c),
      b: () => at && toggle(),
      h: () => at && hold(true),
    };
    const act = keys[event.key.length === 1 ? event.key.toLowerCase() : event.key];
    if (!act) return;
    event.preventDefault();
    act();
  });
  addEventListener("popstate", () => {
    at = start();
    draw();
    aside();
  });
  let resized = 0;
  addEventListener("resize", () => {
    cancelAnimationFrame(resized);
    resized = requestAnimationFrame(() => reading() || draw());
  });

  at = start();
  gather();
  draw();
  aside();
})();
