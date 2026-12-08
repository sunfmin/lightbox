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
  // Every card of the project open, in the list's order, with its link there.
  const named = (search) => {
    const query = new URLSearchParams(search);
    return `${query.get("project")} ${query.get("card")}`;
  };
  const links = new Map([...list.querySelectorAll("a.listed")].map((link) => [named(new URL(link.href).search), link]));
  const names = new Map(view.projects.map(({ id, name }) => [id, name]));
  const project = view.open && { ...view.open, name: names.get(view.open.project) };
  const cards = (project ? [...project.cards, textsOf(project), clashesOf(project)] : [])
    .map((card) => ({ card, link: links.get(`${project.project} ${card.key}`) }))
    .filter(({ link }) => link);
  for (const { card, link } of cards) card.name ??= link.querySelector(".name").textContent;
  const apart = ({ kind }) => kind === "texts" || kind === "clashes";
  // The cards passed on this page: what each press passed, and its review.
  const passed = new Map();
  // The text items and clashes judged and sent from this page, by the key
  // each has here; and how many of a card's are left to judge.
  const judged = new Set();
  const picKey = ({ image, version }) => draftKey({ image, version: version.seq });
  const unjudged = ({ card }) =>
    [...(card.texts ?? []).map(({ id }) => textKey(id)), ...card.steps.map((step) => picKey(step.states[0].pictures[0]))].filter(
      (key) => !judged.has(key),
    ).length;
  // Whether nothing of card `c` waits any more; or, laid because its address
  // names it, nothing did.
  const waits = ({ tally }) => tally.new + tally.changed > 0;
  const settled = (c) => passed.has(c) || (apart(cards[c].card) ? !unjudged(cards[c]) : !waits(cards[c].card));
  // What `card` holds in its project's draft, in words; empty for nothing.
  const notes = ({ card }) => {
    const { images, texts } = column.draftOf(project.project);
    const keys = card.kind === "clashes" ? card.steps.map((step) => picKey(step.states[0].pictures[0])) : card.passes.map(draftKey);
    const drafted = { images: keys.map((key) => images[key]).filter(Boolean), texts: (card.texts ?? []).map(({ id }) => texts[id]).filter(Boolean) };
    const { comments, verdicts, texts: agreed } = tally(drafted);
    return words({ comments, verdicts: card.kind === "clashes" ? verdicts : 0, texts: agreed });
  };
  // Whether a press of `card` would leave a picture in the review.
  const holds = ({ card }) => {
    const { images } = column.draftOf(project.project);
    return card.passes.some((pass) => held(images[draftKey(pass)]));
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

  // The address of `place`, and the place an address names; none when it
  // names no card on the page.
  const address = (place) => {
    if (!place) return project ? `/?project=${project.project}` : "/";
    const { card } = cards[place.c];
    const query = new URLSearchParams({ project: project.project, card: card.key });
    for (const [name, value] of [["step", place.s], ["state", place.x], ["variant", place.v]]) if (value) query.set(name, value + 1);
    return `/?${query}`;
  };
  const read = () => {
    const query = new URLSearchParams(location.search);
    const c = cards.findIndex(({ card }) => String(project.project) === query.get("project") && card.key === query.get("card"));
    if (c < 0) return null;
    const number = (name, count) => Math.min(Math.max((Number(query.get(name)) || 1) - 1, 0), Math.max(count - 1, 0));
    const s = number("step", cards[c].card.steps.length);
    const x = number("state", cards[c].card.steps[s]?.states.length ?? 0);
    const state = cards[c].card.steps[s]?.states[x];
    return { c, s, x, v: number("variant", state ? pictures(state).length : 0) };
  };
  // Where the address leads: the place it names, else the first card; on a
  // phone, the list.
  const start = () => read() ?? (narrow.matches || !cards.length ? null : { c: 0, s: 0, x: 0, v: 0 });
  // Where the page opens: an address of no card of the project open is where
  // the person left that project in this browser.
  const enter = () => {
    const was = project && !read() && places.of(project.project);
    if (was) history.replaceState(null, "", was);
    at = start();
    history.replaceState(null, "", address(at));
  };

  // Goes to `place`, kept in the history; a phone shows another card from
  // its top.
  const go = (place) => {
    const another = place?.c !== at?.c;
    at = place;
    history.pushState(null, "", address(place));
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
    if (apart(here().card)) return;
    sideBySide = !sideBySide;
    kept.set(SIDE_BY_SIDE, sideBySide);
    draw();
  };

  // How a picture stands (ADR 0026): its mark, else its level, as a dot
  // titled in words. `of` is what it is the dot of.
  const stands = ({ alignment: { level, mark } }) => mark ?? level;
  const dot = (pic, of) => {
    const made = element("span", `dot ${pic ? stands(pic) : "gap"}`);
    const words = pic ? view.said[stands(pic)] : "Not drawn";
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
        if (left.includes(pic.image)) Object.assign(pic, { alignment: pic.looked, said: undefined, outline: undefined });
    for (const image of left) seen.delete(image);
  };
  // How the steps of `card` stand, in its row of the list.
  const PARTS = { flow: "step", screen: "state", directory: "picture" };
  const steps = ({ card, link }) => {
    const pics = card.steps.map(main);
    const said = [counted(pics.length, PARTS[card.kind]), `${pics.filter((pic) => pic && stands(pic) === "aligned").length} aligned`];
    const gaps = pics.filter((pic) => !pic).length;
    if (gaps) said.push(`${gaps} not drawn`);
    link.querySelector(".counts").textContent = said.join(", ");
    link.querySelector(".pips").replaceChildren(...pics.map((pic, s) => dot(pic, card.steps[s].name)));
  };

  // What the list says: how each card's steps stand, how many text items and clashes are left, each card settled dimmed and ticked, the one open marked.
  const mark = () => {
    cards.forEach((one, c) => {
      const { link } = one;
      link.classList.toggle("passed", settled(c));
      link.querySelector(".tick").textContent = settled(c) ? "✓" : "";
      if (apart(one.card)) link.querySelector(".many").textContent = unjudged(one);
      else steps(one);
      const words = link.querySelector(".words");
      const noted = words.querySelector(".noted") ?? words.appendChild(element("span", "noted"));
      const held = notes(one);
      noted.textContent = held && `${held} not sent`;
      if (at?.c === c) link.setAttribute("aria-current", "true");
      else link.removeAttribute("aria-current");
    });
    desk.classList.toggle("flowing", at !== null);
    if (project) places.keep(project.project, address(at));
    // Where every other page leads back to.
    try {
      sessionStorage.setItem(CAME, JSON.stringify(at && { address: address(at), name: cards[at.c].card.name }));
    } catch {}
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
  // A picture's alignment: its level, what that rests on, and its mark.
  const level = (pic) => {
    if (!pic) return element("p", "badge gap", "No test draws this step yet");
    if (pic.outcome === "clash") return element("p", "badge clash", "Clash");
    const { level: now, mark, looks = 0, comments = 0 } = pic.alignment;
    const made = element("div", `level ${now}`);
    made.append(element("b", "", mark === "acted" ? "Look again" : view.said[now]));
    const rests = [];
    if (looks) rests.push(looks === 1 ? "looked at once" : `looked at ${looks} times`);
    if (comments) rests.push(counted(comments, "comment"));
    if (rests.length) made.append(element("span", "rests", rests.join(", ")));
    if (mark) {
      const marked = element("span", `mark-said ${mark}`, view.said[mark]);
      if (pic.said) marked.append(" ", element("span", "amount", pic.said));
      made.append(marked);
    }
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
  const what = (card) => (card.kind === "flow" ? "flow" : card.kind === "screen" ? "screen" : "pictures");

  // The card's head: whose, its name and description, and what is done
  // with it.
  const head = () => {
    const { card } = here();
    const header = element("header", "head");
    const back = element("a", "back", `All of ${project.name}`);
    back.href = address(null);
    back.addEventListener("click", (event) => {
      event.preventDefault();
      go(null);
    });
    const words = element("div", "words");
    words.append(element("h1", "", card.name));
    if (card.description) words.append(element("p", "", card.description));
    const acts = element("div", "acts");
    const done = passed.get(at.c);
    if (apart(card)) {
      // Each is judged on its own.
    } else if (done) {
      const undo = button("Undo");
      undo.addEventListener("click", () => unpass(at.c));
      acts.append(element("span", "badge pass", "Passed"), undo);
    } else if (!waits(card)) {
      acts.append(element("span", "badge", "Nothing waits here"));
    } else {
      // A picture commented on is not passed (ADR 0018): the press passes
      // the rest.
      const noun = card.kind === "directory" ? "these pictures" : `this ${what(card)}`;
      const name = holds(cards[at.c]) ? "Pass the rest" : `Pass ${noun}`;
      acts.append(keyed(name, "P", () => pass(at.c), "pass"));
    }
    if (!apart(card)) {
      const mode = keyed("Side by side", "B", toggle);
      mode.setAttribute("aria-pressed", String(sideBySide));
      acts.append(mode);
    }
    acts.append(switches);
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
      const caption = element("span", "cap");
      if (card.kind !== "clashes") caption.append(dot(main(one)));
      if (one.number) caption.append(element("b", "", `${one.number} `));
      caption.append(one.name);
      pressed.append(frame, caption);
      pressed.addEventListener("click", () => go({ c: at.c, s, x: 0, v: 0 }));
      item.append(pressed);
      steps.append(item);
    });
    const nav = element("div", "steps");
    const by = element("div", "by");
    by.append(
      keyed("Previous step", "←", () => step(-1)),
      keyed("Next step", "→", () => step(1)),
      keyed("Previous card", "K", () => turn(-1)),
      keyed("Next card", "J", () => turn(1)),
    );
    nav.append(steps, by);
    return nav;
  };
  const STRIP = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--desk-step")) || 88;

  // What follows the draft on the card open: the picture's marks, the
  // verdicts pressed.
  let follows = [];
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
  const clash = (pic) => {
    const made = element("div", "clash");
    const draft = () => column.draftOf(project.project);
    const now = () => draft().images[picKey(pic)]?.verdict ?? null;
    const choose = (verdict) => {
      entry(draft(), described(pic)).verdict = verdict;
      column.changed(draft(), verdict && `verdict ${picKey(pic)}`);
    };
    const from = element("p", "quiet");
    const { baseline: before, version } = pic;
    from.append(`v${version.seq} from `, linked(`batch #${version.batch}`, `/batches/${version.batch}`));
    if (before) from.append(`, against v${before.seq}${before.verdict === "pass" ? ", which you passed" : ""}`);
    from.append(", waiting since ", since(pic.since));
    made.append(judged.has(picKey(pic)) ? sentAlready() : verdicts(["pass", "needs_change"], now, choose), from);
    times(made);
    return made;
  };

  // The project's text items, each read and judged here: accepted, or
  // ignored with a note, as a record in the column.
  const texts = () => {
    const { card } = here();
    const section = element("section", "texts");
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
      from.append(`By ${text.submitter} on ${text.branch ?? "(detached)"} ${(text.commit ?? "").slice(0, 7)}, `, since(text.created_at));
      if (text.image) {
        const { image, title, seq } = text.image;
        from.append(", about ", linked(`${title} v${seq}`, `/images/${image}/versions/${seq}`));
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

  // Beside the picture: the step's name, its alignment, its description,
  // its other states and the variants it is also drawn in.
  const about = () => {
    const { card, step: one, state: shown, pic } = here();
    const side = element("div", "about");
    side.append(element("h2", "", shown && at.x ? shown.state : one.name), level(pic));
    if (shown?.only) side.append(element("p", "badge other", `Only in ${shown.only}`));
    if (before(pic)) side.append(holder());
    if (one.description) side.append(element("p", "", one.description));
    if (card.kind === "clashes") side.append(clash(pic));
    if (one.states.length > 1) {
      side.append(element("h3", "", "Its states"));
      const states = element("ul", "choices");
      one.states.forEach((each, x) => {
        const chosen = button("");
        chosen.append(dot(each.pictures[0]), each.state);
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
  const before = (pic) => (pic && pic.outcome !== "clash" ? pic.baseline : null);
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

  // The picture: this version as wide as fits, however tall (ADR 0024), the
  // change outlined; side by side, the baseline beside it where the eye sees
  // a change, and always beside a clash. The close-up lies beside them in the
  // room they leave, else in `side`: it takes none of theirs.
  const picture = (room, side) => {
    const { step: one, pic } = here();
    const shown = element("div", "view");
    if (!pic) {
      shown.append(element("p", "gap", `No test draws “${one.name}” yet.`));
      return shown;
    }
    const two = pic.baseline && (pic.outcome === "clash" || (sideBySide && !pic.unseen));
    const columns = two ? 2 : 1;
    const box = { width: (room.width - (columns - 1) * GAP) / columns, height: Infinity };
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
    const named = `This version, v${pic.version.seq}${pic.variant ? `, ${pic.variant}` : ""}`;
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
  // `pic`, of the card open, as a draft keeps it.
  const described = ({ image, path, version: { seq, batch, sha256, width, height } }) => ({
    image,
    version: seq,
    batch,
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
    if (pic.outline) frame.append(outline(pic));
    follows.push(column.commented(frame, project.project, described(pic)));
  };
  const GAP = 24;
  const CAPTION = 28;

  // The status of the last press, kept across draws.
  const status = element("div", "said");
  status.setAttribute("role", "status");

  // A look (ADR 0026): the picture open, loaded, in a window in front and
  // visible for as long as Rust says, without a break. Sent once until a
  // break, at this page's time; whether it counts is the server's to say. A
  // browser driven by automation sends none, and one not sent is let go.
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
    if (!pic || navigator.webdriver || document.visibilityState !== "visible" || !document.hasFocus()) {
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
    const again = last === address(at);
    last = address(at);
    if (at === null) {
      work.replaceChildren(switches);
      watch();
      return;
    }
    const from = again && scroller();
    const down = from ? from.scrollTop / from.scrollHeight : null;
    lay();
    if (down !== null) scroller().scrollTop = down * scroller().scrollHeight;
    for (const follow of follows) follow();
    watch();
    cards[at.c].link.scrollIntoView({ block: "nearest" });
  };
  // What scrolls the picture: its stage, or on a phone the page.
  const scroller = () => (narrow.matches ? document.scrollingElement : work.querySelector(".stage, .texts"));
  const lay = () => {
    if (reading()) {
      work.replaceChildren(status, head(), texts());
      return;
    }
    const stage = element("section", "stage");
    work.replaceChildren(status, head(), strip(), stage);
    const side = about();
    stage.append(side);
    // Less the room kept for its scrollbar.
    const { clientWidth: wide, clientHeight: tall } = stage;
    const across = narrow.matches ? wide : wide - side.getBoundingClientRect().width - GAP;
    stage.append(picture({ width: Math.max(across - 2 * GAP, 120), height: Math.max(tall - 2 * GAP, 192) }, side));
    work.querySelector(".run [aria-current]")?.scrollIntoView({ block: "nearest", inline: "nearest" });
  };

  // A card passed (ADR 0018), then on to the next card waiting.
  const pass = async (c) => {
    if (settled(c) || apart(cards[c].card)) return;
    const { card } = cards[c];
    const draft = column.draftOf(project.project);
    const said = element("p");
    status.replaceChildren(said);
    const done = await pressPass(draft, card.passes, card.name, said);
    if (!done) return;
    keep(draft);
    column.gather();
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
    const draft = column.draftOf(project.project);
    if (!(await undoPass(draft, done, said))) return;
    keep(draft);
    column.gather();
    passed.delete(c);
    status.replaceChildren();
    go({ c, s: 0, x: 0, v: 0 });
  };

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
      location.href = comparisonOf(one, number);
      return;
    }
    go(place);
    document.getElementById(`draft-${one.image}-${one.version}-${number}`)?.querySelector(".tag").focus();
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
  // The project's newest batch waiting here: what a summary alone is of.
  const newest = (id) => {
    const batches = (id === project?.project ? project.cards : [])
      .flatMap((card) => card.steps.flatMap((step) => step.states.flatMap((state) => pictures(state))))
      .map((pic) => pic.version.batch);
    return batches.length ? Math.max(...batches) : null;
  };
  // The review column beside the desk. A draft changed is followed by the
  // list's counts, the card's head and what `follows` it, the picture
  // fitted anew where its room is another; once sent, what was judged is
  // settled, and a review an agent waited on is no longer listed.
  const column = reviewing({
    names,
    title: (one) => {
      const place = find(one);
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
      for (const one of images) judged.add(draftKey(one));
      for (const one of texts) judged.add(textKey(one.text));
      for (const { review } of sent) list.querySelector(`.awaited[data-review="${review}"]`)?.remove();
      draw();
    },
  });

  // The width or the appearance shown, chosen as `lightbox display`'s Request
  // (ADR 0025): the page is loaded again at the same card, step and state.
  const display = switches.querySelector(".display");
  display.addEventListener("click", async (event) => {
    const chosen = event.target.closest("button");
    if (!chosen || chosen.getAttribute("aria-pressed") === "true") return;
    const request = { command: "display", [chosen.name]: chosen.value };
    await post("/api/display", request, display.querySelector("output"), "not chosen", () => {
      if (at) history.replaceState(null, "", address({ ...at, v: 0 }));
      location.reload();
    });
  });
  // The list's links open their card here.
  list.addEventListener("click", (event) => {
    const link = event.target.closest("a.listed");
    if (!link || event.metaKey || event.ctrlKey || event.shiftKey) return;
    event.preventDefault();
    const c = cards.findIndex((one) => one.link === link);
    if (c >= 0) go({ c, s: 0, x: 0, v: 0 });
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
      g: () => switching(true),
    };
    const act = keys[event.key.length === 1 ? event.key.toLowerCase() : event.key];
    if (!act) return;
    event.preventDefault();
    act();
  });
  addEventListener("popstate", () => {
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

  enter();
  column.gather();
  draw();
})();
