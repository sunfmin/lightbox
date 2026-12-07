// The desk (ADR 0021; docs/design.md, Layout): the list web/desk.rs drew,
// and beside it the chosen card's flow and one picture, laid here from the
// view's JSON. Nothing navigates away: a card, a step, a state and a
// variant are each an address, kept in the history. It runs after
// page.js, whose helpers it uses: `element`, `button`, `post`, `offered`,
// `crop`, `kept`, `drafted`, `keep` and `counted`.
(() => {
  const desk = document.querySelector(".desk");
  const laid = document.getElementById("laid");
  if (!desk || !laid) return;
  const view = JSON.parse(laid.textContent);
  const work = desk.querySelector(".work");
  const list = desk.querySelector(".list");
  const left = list.querySelector(".left");

  // Every card, in the list's order, with its project and its link there.
  const links = new Map([...list.querySelectorAll("a.listed")].map((link) => [`${link.dataset.project} ${link.dataset.key}`, link]));
  const cards = view.desk.flatMap((project) =>
    project.cards.map((card) => ({ project, card, link: links.get(`${project.project} ${card.key}`) })),
  );
  // The cards passed on this page: what each press passed, and its review.
  const passed = new Map();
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
  // The next card waiting `by` from `from`, passed ones skipped; none past
  // the last.
  const waiting = (from, by) => {
    for (let c = from + by; c >= 0 && c < cards.length; c += by) if (!passed.has(c)) return c;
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

  // What the list says: how many cards are left, each passed one dimmed
  // and ticked, the one open marked.
  const mark = () => {
    const count = cards.length - passed.size;
    left.textContent = `${counted(count, "card")} left`;
    cards.forEach(({ link }, c) => {
      link.classList.toggle("passed", passed.has(c));
      link.querySelector(".tick").textContent = passed.has(c) ? "✓" : "";
      if (at?.c === c) link.setAttribute("aria-current", "true");
      else link.removeAttribute("aria-current");
    });
    desk.classList.toggle("flowing", at !== null);
  };

  // A version's picture as large as `room`, never larger than its points:
  // its width and height in CSS pixels, and its source, scaled down by the
  // server where that is still sharp.
  const fitted = (version, room) => {
    const scale = version.scale || 1;
    const [wide, tall] = [version.width / scale, version.height / scale];
    const by = Math.min(1, room.width / wide, room.height / tall);
    const width = Math.max(1, Math.floor(wide * by));
    const height = Math.max(1, Math.floor(tall * by));
    const need = width * Math.min(devicePixelRatio || 1, 2);
    const enough = offered.find((pixels) => pixels >= need && pixels < version.width);
    return { width, height, src: enough ? `/thumbnails/${version.sha256}/${enough}` : `/blobs/${version.sha256}` };
  };
  const img = (version, room) => {
    const { width, height, src } = fitted(version, room);
    const made = element("img");
    Object.assign(made, { src, alt: "", width, height, decoding: "async" });
    return made;
  };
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
    } else said.textContent = pic.outcome === "new" ? "New" : "Unchanged";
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
    acts.append(keyed(baseline ? "Hide the baseline" : "Show the baseline", "B", toggle, "baseline"));
    const done = passed.get(at.c);
    if (done) {
      const undo = button("Undo");
      undo.addEventListener("click", () => unpass(at.c));
      acts.append(element("span", "badge pass", "Passed"), undo);
    } else {
      const noun = card.kind === "directory" ? "these pictures" : `this ${what(card)}`;
      acts.append(keyed(`Pass ${noun}`, "P", () => pass(at.c), "pass"));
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
      if (first) frame.append(img(first.version, { width: 4 * STRIP, height: STRIP }));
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

  // Beside the picture: the step's name, what changed, its description,
  // its other states and the variants it is also drawn in.
  const about = () => {
    const { step: one, state: shown, pic } = here();
    const side = element("div", "about");
    side.append(element("h2", "", shown && at.x ? shown.state : one.name), outcome(pic, one));
    if (one.description) side.append(element("p", "", one.description));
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
    if (pic?.outline && pic.baseline) {
      side.append(element("h3", "", "Close up"));
      const geometry = { shape: "region", ...pic.outline };
      const close = element("div", "close");
      for (const [name, version] of [["Baseline", pic.baseline], ["Now", pic.version]]) {
        const figure = element("figure");
        figure.append(crop(version, geometry), element("figcaption", "", name));
        close.append(figure);
      }
      side.append(close);
    }
    if (pic) {
      const page = element("a", "", "Its page, to comment on it");
      page.href = `/images/${pic.image}/versions/${pic.version.seq}`;
      side.append(element("p", "path", pic.path), page);
    }
    return side;
  };

  // The picture: the baseline and this version side by side, as large as
  // fit, the change outlined; new, unchanged to the eye, or the baseline
  // hidden, this version alone.
  const picture = (room) => {
    const { step: one, pic } = here();
    const shown = element("div", "view");
    if (!pic) {
      shown.append(element("p", "gap", `No test draws “${one.name}” yet.`));
      return shown;
    }
    const two = baseline && pic.baseline && pic.outcome === "changed" && !unseen(pic);
    const columns = two ? 2 : 1;
    const box = { width: (room.width - (columns - 1) * GAP) / columns, height: room.height - CAPTION };
    const figure = (version, caption, link) => {
      const made = element("figure");
      const frame = element(link ? "a" : "span", "fit");
      if (link) frame.href = `/images/${pic.image}/versions/${pic.version.seq}`;
      frame.append(img(version, box));
      if (link && pic.outline) frame.append(outline(pic));
      made.append(element("figcaption", "", caption), frame);
      return made;
    };
    if (two) shown.append(figure(pic.baseline, `Baseline, v${pic.baseline.seq}`, false));
    shown.append(figure(pic.version, `${two ? "This version" : "This version alone"}, v${pic.version.seq}${pic.variant ? `, ${pic.variant}` : ""}`, true));
    return shown;
  };
  const GAP = 24;
  const CAPTION = 28;

  // The status of the last press, kept across draws.
  const status = element("div", "said");
  status.setAttribute("role", "status");

  // The card open, drawn in the work's place.
  const draw = () => {
    mark();
    if (at === null) {
      work.replaceChildren();
      return;
    }
    const stage = element("section", "stage");
    work.replaceChildren(status, head(), strip(), stage);
    const side = about();
    stage.append(side);
    const room = stage.getBoundingClientRect();
    const across = narrow.matches ? room.width : room.width - side.getBoundingClientRect().width - GAP;
    const tall = narrow.matches ? innerHeight * 0.8 : Math.max(room.height, 240);
    stage.append(picture({ width: Math.max(across - 2 * GAP, 120), height: Math.max(tall - 2 * GAP, 160) }));
    work.querySelector(".run [aria-current]")?.scrollIntoView({ block: "nearest", inline: "nearest" });
    cards[at.c].link.scrollIntoView({ block: "nearest" });
  };

  // A card passed (ADR 0018): each version it shows that no review judged,
  // in one review of no batch, which files no issue; one the review being
  // written comments on or judges needs change stays in it as needs
  // change. Then on to the next card waiting.
  const id = ({ image, version }) => `${image}:${version}`;
  const pass = async (c) => {
    if (passed.has(c)) return;
    const { project, card } = cards[c];
    const draft = drafted(project.project);
    const stays = (one) => {
      const drafted_ = draft.images[id(one)];
      return drafted_ && (drafted_.comments.length || drafted_.verdict === "needs_change");
    };
    const held = card.passes.filter(stays);
    const passing = card.passes.filter((one) => !stays(one));
    status.replaceChildren();
    let review = null;
    if (passing.length) {
      const images = passing.map(({ image, version }) => ({ image, version, verdict: "pass", comments: [] }));
      const request = { command: "submit", review: { batch: null, summary: "", images } };
      const said = element("p");
      status.append(said);
      if (!(await post("/api/submit", request, said, `${card.name}: not passed`, (answer) => (review = answer.review)))) return;
    }
    const before = passing.map((one) => [id(one), draft.images[id(one)]]).filter(([, one]) => one);
    for (const one of held) draft.images[id(one)].verdict = "needs_change";
    for (const one of passing) delete draft.images[id(one)];
    keep(draft);
    passed.set(c, { review, before });
    const states = new Set(passing.map(({ state }) => state));
    for (const { state } of held) states.delete(state);
    const said = element("p");
    said.append(element("b", "", card.name), `: ${counted(states.size, card.kind === "directory" ? "picture" : "state")} passed`);
    if (held.length) said.append(`; ${counted(held.length, "picture")} in your review, to submit as needs change`);
    if (review !== null) {
      const undo = button("Undo");
      undo.addEventListener("click", () => unpass(c));
      said.append(" ", undo);
    }
    status.replaceChildren(said);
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
    if (!(await post("/api/undo", { command: "undo", review: done.review }, said, "not undone"))) return;
    const draft = drafted(cards[c].project.project);
    for (const [key, one] of done.before) draft.images[key] ??= one;
    keep(draft);
    passed.delete(c);
    status.replaceChildren();
    go({ c, s: 0, x: 0, v: 0 });
  };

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
    };
    const act = keys[event.key.length === 1 ? event.key.toLowerCase() : event.key];
    if (!act) return;
    event.preventDefault();
    act();
  });
  addEventListener("popstate", () => {
    at = read() ?? (narrow.matches || !cards.length ? null : { c: 0, s: 0, x: 0, v: 0 });
    draw();
  });
  let resized = 0;
  addEventListener("resize", () => {
    cancelAnimationFrame(resized);
    resized = requestAnimationFrame(draw);
  });

  // The place the address names; else, on a wide window, the first card.
  at = read() ?? (narrow.matches || !cards.length ? null : { c: 0, s: 0, x: 0, v: 0 });
  draw();
})();
