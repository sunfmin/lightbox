// Each time in the reader's own zone; one in a cell marked `ago` as how
// long ago it was, by the reader's clock, the time itself its title.
const ago = (seconds) => {
  const units = [["day", 86400], ["hour", 3600], ["minute", 60]];
  for (const [unit, size] of units) {
    const count = Math.floor(seconds / size);
    if (count >= 1) return `${count} ${unit}${count === 1 ? "" : "s"}`;
  }
  return "under a minute";
};
const times = (root) => {
  for (const time of root.querySelectorAll("time[data-epoch]")) {
    const at = new Date(Number(time.dataset.epoch) * 1000);
    if (time.closest(".ago")) {
      time.title = at.toLocaleString();
      time.textContent = ago(Math.max(0, (Date.now() - at) / 1000));
    } else time.textContent = at.toLocaleString();
  }
};

// The comparison's overlay: this version faded, each pixel that differs
// from the baseline's in the pencil, drawn at the version's scale as its
// picture is.
const load = (src) =>
  new Promise((done, failed) => {
    const image = new Image();
    image.onload = () => done(image);
    image.onerror = failed;
    image.src = src;
  });

// The pencil, the page's accent: page.css's token, as red, green, blue.
const pencil = () => {
  const hex = getComputedStyle(document.documentElement).getPropertyValue("--pencil").trim();
  return [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16));
};

const overlay = (canvas) =>
  Promise.all([load(canvas.dataset.base), load(canvas.dataset.new)]).then(([base, now]) => {
    if (!canvas.near) return;
    const width = Math.max(base.naturalWidth, now.naturalWidth);
    const height = Math.max(base.naturalHeight, now.naturalHeight);
    canvas.width = width;
    canvas.height = height;
    canvas.style.width = `${width / (Number(canvas.dataset.scale) || 1)}px`;
    canvas.style.aspectRatio = `${width} / ${height}`;
    const context = canvas.getContext("2d");
    const sample = (image) => {
      context.clearRect(0, 0, width, height);
      context.drawImage(image, 0, 0);
      return context.getImageData(0, 0, width, height);
    };
    const a = sample(base).data;
    const overlay = sample(now);
    const b = overlay.data;
    const marked = pencil();
    let differ = 0;
    for (let i = 0; i < a.length; i += 4) {
      const same = a[i] === b[i] && a[i + 1] === b[i + 1] && a[i + 2] === b[i + 2] && a[i + 3] === b[i + 3];
      if (same) {
        const grey = 255 - (255 - (b[i] + b[i + 1] + b[i + 2]) / 3) * 0.3;
        b.set([grey, grey, grey, 255], i);
      } else {
        differ += 1;
        b.set([...marked, 255], i);
      }
    }
    context.putImageData(overlay, 0, 0);
    const said = canvas.closest("figure").querySelector("output");
    if (said) said.textContent = `${differ} of ${width * height} pixels differ.`;
  });

// Each is drawn while it is near the window (one folded away, once it is
// opened) and let go past it, its place kept: an inbox of clashes holds
// many, each of whole pictures, more than a browser holds at once.
const nearing = new IntersectionObserver(
  (seen) => {
    for (const { isIntersecting, target } of seen) {
      target.near = isIntersecting;
      if (isIntersecting) overlay(target);
      else if (target.style.aspectRatio) target.width = target.height = 0;
    }
  },
  { rootMargin: "100%" },
);
for (const canvas of document.querySelectorAll("canvas[data-new]")) nearing.observe(canvas);

// A command's Request posted to the pages' own path (a browser speaks
// only to the pages): `done` given the answer on success, else what went
// wrong in `said`; whether it was taken.
const post = async (path, request, said, failed, done = () => {}) => {
  try {
    const response = await fetch(path, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(request),
    });
    const answer = await response.json();
    if (!response.ok) {
      said.textContent = answer.error || `refused: ${response.status}`;
      return false;
    }
    done(answer);
    return true;
  } catch (error) {
    said.textContent = `${failed}: ${error}`;
    return false;
  }
};

const element = (tag, className, text) => {
  const made = document.createElement(tag);
  if (className) made.className = className;
  if (text !== undefined) made.textContent = text;
  return made;
};
const button = (text, type = "button") => {
  const made = element("button", "", text);
  made.type = type;
  return made;
};

// The widths the server scales a picture down to.
const offered = document.documentElement.dataset.thumbnails.split(" ").map(Number);
// The widest a crop is, page.css's token.
const cropWide = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--crop-wide"));

// A crop of a version's picture around `geometry`, the mark drawn on it;
// with none, the whole picture. Small, with room around the mark, unless
// `close` says how many of the picture's pixels it is wide (`wide`) and
// how many the page shows them in (`shown`).
const crop = (one, geometry, close = null) => {
  const frame = element("span", "crop");
  const picture = element("img");
  picture.alt = "";
  picture.loading = "lazy";
  frame.append(picture);
  const { width, height } = one;
  const aspect = 4 / 3;
  const [x, y, across, down] = geometry
    ? [geometry.x, geometry.y, geometry.width ?? 0, geometry.height ?? 0]
    : [0, 0, width, height];
  const around = geometry ? Math.max(across * 1.6, down * 1.6 * aspect, width * 0.3) : Math.max(width, height * aspect);
  const { wide, shown } = close ?? { wide: around, shown: cropWide };
  const tall = wide / aspect;
  // The least width sharp on a 2x screen, else the whole picture.
  const enough = offered.find((at) => at >= (2 * shown * width) / wide && at < width);
  picture.src = enough ? `/thumbnails/${one.sha256}/${enough}` : `/blobs/${one.sha256}`;
  const fit = (at, size, room, whole) =>
    room >= whole ? (whole - room) / 2 : Math.min(Math.max(at + size / 2 - room / 2, 0), whole - room);
  const left = fit(x, across, wide, width);
  const top = fit(y, down, tall, height);
  const percent = (part, whole) => `${(part * 100) / whole}%`;
  Object.assign(picture.style, {
    width: percent(width, wide),
    height: percent(height, tall),
    left: percent(-left, wide),
    top: percent(-top, tall),
  });
  if (geometry) {
    const mark = element("span", `crop-mark ${geometry.shape}`);
    Object.assign(mark.style, {
      left: percent(x - left, wide),
      top: percent(y - top, tall),
      width: geometry.shape === "region" ? percent(across, wide) : "",
      height: geometry.shape === "region" ? percent(down, tall) : "",
    });
    frame.append(mark);
  }
  return frame;
};

// What the server drew of a review's receipt (web/receipt.rs) or of the
// reviews listed, finished here: its times, and each crop it left a place
// for.
const finished = (root) => {
  times(root);
  for (const place of root.querySelectorAll(".crop[data-sha256]")) {
    const { sha256, width, height, geometry } = place.dataset;
    const one = { sha256, width: Number(width), height: Number(height) };
    place.replaceWith(crop(one, geometry ? JSON.parse(geometry) : null));
  }
  return root;
};
finished(document);

// The page at `path`, as the server draws it now; a failure to read it
// thrown.
const drawn = async (path) => {
  const response = await fetch(path);
  if (!response.ok) throw new Error(`${path}: ${response.status}`);
  return new DOMParser().parseFromString(await response.text(), "text/html");
};
// The part `selector` finds of it.
const part = async (path, selector) => {
  const read = (await drawn(path)).querySelector(selector);
  if (!read) throw new Error(`${path} has no ${selector}`);
  return finished(document.adoptNode(read));
};
// A review's receipt; one that cannot be read says so in its place.
const receipt = (review) =>
  part(`/reviews/${review}`, "article.receipt").catch((error) =>
    element("article", "receipt", `Review #${review} is submitted, but what it holds could not be read: ${error.message}`),
  );
// The reviews this page lists, read anew in place: the page is not
// reloaded. Not reached, the list stays as it was.
const relist = async () => {
  const listed = document.querySelector("#reviews");
  if (!listed) return;
  try {
    listed.replaceWith(await part(location.pathname + location.search, "#reviews"));
  } catch {}
};

// The dialog over the page: the receipts of `reviews`, those not
// delivered first, after what was `unsent`.
const receipts = document.querySelector("dialog.receipts");
const showReceipts = async (reviews, unsent = []) => {
  const read = await Promise.all(reviews.map(receipt));
  const waiting = (one) => Number(one.matches(".undelivered"));
  read.sort((a, b) => waiting(b) - waiting(a));
  const body = receipts.querySelector(".body");
  body.replaceChildren(...unsent, ...read);
  if (!receipts.open) receipts.showModal();
  body.scrollTop = 0;
};
// Closed by a click outside it (its button and Escape are the dialog's
// own): a press that began inside, text being selected, closes nothing.
// The wheel outside it leaves the page where it is; the page's overflow
// is not hidden for that, as a page reflowed for its scrollbar moves.
if (receipts) {
  let outside = false;
  receipts.addEventListener("pointerdown", (event) => (outside = event.target === receipts));
  const wheel = (event) => {
    const body = event.target.closest(".body");
    if (!body || body.scrollHeight <= body.clientHeight) event.preventDefault();
  };
  receipts.addEventListener("wheel", wheel, { passive: false });
  receipts.addEventListener("click", (event) => {
    if (outside && event.target === receipts) receipts.close();
  });
}

// An undelivered review delivered again, as `lightbox deliver`'s Request,
// from its receipt or the list: both then say where it went.
const deliver = async (button) => {
  const said = button.nextElementSibling;
  const { review } = button.dataset;
  said.textContent = "Delivering…";
  button.disabled = true;
  const taken = await post("/api/deliver", { command: "deliver", review: Number(review) }, said, "not delivered");
  button.disabled = false;
  if (!taken) return;
  const shown = button.closest("article.receipt");
  await Promise.all([relist(), shown && receipt(review).then((now) => shown.replaceWith(now))]);
  for (const still of document.querySelectorAll(`button.deliver[data-review="${review}"] + output`))
    still.textContent = "Still not delivered.";
};
document.addEventListener("click", (event) => {
  const button = event.target.closest("button.deliver");
  if (button) deliver(button);
  const link = event.target.closest("#reviews a[href^='/reviews/']");
  if (!link || !receipts || event.metaKey || event.ctrlKey || event.shiftKey) return;
  event.preventDefault();
  showReceipts([link.pathname.split("/").at(-1)]);
});

// The languages shown, chosen as `lightbox languages`' Request.
const languages = document.querySelector("details.languages form");
if (languages) {
  languages.addEventListener("submit", async (event) => {
    event.preventDefault();
    const choose = new FormData(languages).getAll("language");
    const said = languages.querySelector("output");
    await post("/api/languages", { command: "languages", choose }, said, "not chosen", () => location.reload());
  });
}

// The comparisons' scale: each picture fitted to its column's width, or
// at its actual size; the choice kept in this browser.
const zoom = document.querySelector("button.zoom");
if (zoom) {
  const pairs = document.querySelectorAll(".pair");
  const show = (actual) => {
    for (const pair of pairs) pair.classList.toggle("actual", actual);
    zoom.setAttribute("aria-pressed", String(actual));
  };
  try {
    show(localStorage.getItem("lightbox-zoom") === "actual");
  } catch {}
  zoom.addEventListener("click", () => {
    const actual = zoom.getAttribute("aria-pressed") !== "true";
    show(actual);
    try {
      localStorage.setItem("lightbox-zoom", actual ? "actual" : "fit");
    } catch {}
  });
}

// What this browser keeps (`kept.tab`: this tab, while it is open): a
// key's JSON, nothing when it holds none or storage is closed to the page;
// a write that fails is lost quietly.
const keeper = (storage) => ({
  get(key) {
    try {
      return JSON.parse(storage().getItem(key));
    } catch {
      return null;
    }
  },
  set(key, value) {
    try {
      storage().setItem(key, JSON.stringify(value));
    } catch {}
  },
  remove(key) {
    try {
      storage().removeItem(key);
    } catch {}
  },
  keys() {
    try {
      return Object.keys(storage());
    } catch {
      return [];
    }
  },
});
const kept = { ...keeper(() => localStorage), tab: keeper(() => sessionStorage) };

// An inbox's cards (docs/design.md, Layout): which are open, and which
// fold of a step's other states, kept for this tab while it goes to a
// comparison and back; a fold's states open in a row of their own.
const unfold = (card) => {
  const key = `lightbox-open-${location.pathname}`;
  const name = (fold) => `${card.dataset.key}#${fold.dataset.under ?? ""}`;
  const row = (fold) => fold.closest(".flow").querySelector(`.off[data-under="${fold.dataset.under}"]`);
  const before = new Set(kept.tab.get(key) ?? []);
  for (const fold of [card, ...card.querySelectorAll("details.fold")]) {
    if (before.has(name(fold))) fold.open = true;
    if (fold.matches(".fold")) row(fold).hidden = !fold.open;
    fold.addEventListener("toggle", () => {
      if (fold.matches(".fold")) row(fold).hidden = !fold.open;
      const opened = new Set(kept.tab.get(key) ?? []);
      if (fold.open) opened.add(name(fold));
      else opened.delete(name(fold));
      kept.tab.set(key, [...opened]);
    });
  }
  return card;
};
for (const card of document.querySelectorAll("details.card")) unfold(card);
// The card `key` of `page`; none for one nothing waits on.
const cardOf = (page, key) => [...page.querySelectorAll("details.card")].find((card) => card.dataset.key === key);
// The cards `keys` laid on this page as the server deals them now, each in
// place of `at(key)`, else of the one there; one nothing waits on any more
// leaves. A failure to read them thrown.
const deal = async (keys, at = () => null) => {
  const page = await drawn(location.pathname);
  for (const key of keys) {
    const now = cardOf(page, key);
    const [place, old] = [at(key), cardOf(document, key)];
    if (place) old?.remove();
    (place ?? old)?.replaceWith(...(now ? [unfold(finished(document.adoptNode(now)))] : []));
  }
};

// The review being written: one draft per project, whatever page it was
// written on, kept in this browser until it is submitted. Each version in
// it keeps the batch it was judged in, its review's, and what the panel
// shows of it (its path, picture and size); each text item its title.
const DRAFT = "lightbox-draft-";
const drafted = (project, name) => {
  const draft = kept.get(DRAFT + project) ?? {};
  draft.project = project;
  draft.name = name ?? draft.name ?? `project ${project}`;
  draft.summary ??= "";
  draft.images ??= {};
  draft.texts ??= {};
  return draft;
};
// A draft kept, without the versions and text items it holds nothing
// of; one holding nothing at all is removed.
const keep = (draft) => {
  for (const [id, one] of Object.entries(draft.images)) if (!one.verdict && !one.comments.length) delete draft.images[id];
  for (const [id, one] of Object.entries(draft.texts)) if (!one.verdict && !one.note) delete draft.texts[id];
  if (tally(draft).total || draft.summary.trim()) kept.set(DRAFT + draft.project, draft);
  else kept.remove(DRAFT + draft.project);
};

// A draft's records, counted: each comment, each verdict, each text item
// judged; and in words, "2 comments and 1 verdict".
const tally = (draft) => {
  const images = Object.values(draft.images);
  const comments = images.reduce((sum, one) => sum + one.comments.length, 0);
  const verdicts = images.filter((one) => one.verdict).length;
  const texts = Object.values(draft.texts).filter((one) => one.verdict || one.note).length;
  return { comments, verdicts, texts, total: comments + verdicts + texts };
};
const counted = (count, one) => `${count} ${one}${count === 1 ? "" : "s"}`;
const words = ({ comments, verdicts, texts }) => {
  const parts = [
    [comments, "comment"],
    [verdicts, "verdict"],
    [texts, "text item"],
  ]
    .filter(([count]) => count)
    .map(([count, one]) => counted(count, one));
  return parts.length < 2 ? parts.join("") : `${parts.slice(0, -1).join(", ")} and ${parts.at(-1)}`;
};

// A page's view as `/api` answers it: its JSON, or null when nothing is
// there; a failure to reach it thrown.
const view = async (path) => {
  const response = await fetch(`/api${path}`);
  if (response.status === 404) return null;
  if (!response.ok) throw new Error(`${path}: ${response.status}`);
  return response.json();
};

// The drafts written before there was one per project, under a key per
// batch (`lightbox-review-<batch>`), per project's inbox
// (`lightbox-review-inbox-<project>`) and for versions reviewed on their
// own (`lightbox-review-own`), moved each into its project's draft: each
// version's project, picture and batch asked of its comparison's view.
// What is moved leaves the old draft at once, so a failure part way
// moves nothing twice; the old key goes once it is empty.
const OLD = "lightbox-review-";
const migrate = async () => {
  for (const key of kept.keys().filter((key) => key.startsWith(OLD))) {
    const old = kept.get(key);
    if (!old || typeof old !== "object") {
      kept.remove(key);
      continue;
    }
    old.images ??= {};
    old.texts ??= {};
    const inbox = key.startsWith(`${OLD}inbox-`) ? Number(key.slice(`${OLD}inbox-`.length)) : null;
    let project = inbox === null ? null : { id: inbox, project: undefined };
    try {
      for (const [id, one] of Object.entries(old.images)) {
        const shown = (one.verdict || one.comments?.length) && (await view(`/images/${one.image}/versions/${one.version}`));
        if (shown) {
          project = shown.project;
          const draft = drafted(project.id, project.project);
          const { version } = shown;
          const into = (draft.images[id] ??= { image: one.image, version: one.version, verdict: null, comments: [] });
          into.verdict ??= one.verdict ?? null;
          into.comments.push(...(one.comments ?? []));
          into.batch ??= one.batch ?? old.batch ?? version.batch;
          Object.assign(into, { path: shown.path, sha256: version.sha256, width: version.width, height: version.height });
          keep(draft);
        }
        delete old.images[id];
        kept.set(key, old);
      }
      if (!project && old.batch && (Object.keys(old.texts).length || old.summary?.trim()))
        project = (await view(`/batches/${old.batch}`))?.project ?? null;
      if (project) {
        project.project ??= (await view(`/projects/${project.id}`))?.project.project;
        const draft = drafted(project.id, project.project);
        for (const [id, one] of Object.entries(old.texts)) {
          draft.texts[id] ??= { text: Number(id), verdict: one.verdict ?? null, note: one.note ?? "", title: `text item #${id}` };
        }
        const summary = old.summary?.trim();
        if (summary && !draft.summary.includes(summary)) draft.summary = [draft.summary.trim(), summary].filter(Boolean).join("\n");
        keep(draft);
      }
      kept.remove(key);
    } catch {
      // Not reached now: kept as it is, moved on a later load.
    }
  }
};

// Every project's draft this browser keeps and has not sent, listed where
// the page has room for it (the first page, the project list): how many
// of what, each linked to its project's inbox, where it is submitted.
const unsent = (list) => {
  const drafts = kept
    .keys()
    .filter((key) => key.startsWith(DRAFT))
    .map((key) => drafted(Number(key.slice(DRAFT.length))))
    .filter((draft) => tally(draft).total || draft.summary.trim());
  if (!drafts.length) return;
  const heading = document.createElement("h2");
  heading.textContent = "Not sent yet";
  const said = document.createElement("p");
  said.className = "quiet";
  said.textContent = "Kept in this browser until you submit them, on the project's inbox or any page of it with the review beside.";
  const items = document.createElement("ul");
  for (const draft of drafts) {
    const item = document.createElement("li");
    const link = document.createElement("a");
    link.href = `/projects/${draft.project}/inbox`;
    link.textContent = draft.name;
    const counts = tally(draft);
    const count = document.createElement("span");
    count.className = "badge unsent";
    count.textContent = counts.total ? `${words(counts)}, not sent yet` : "a summary, not sent yet";
    item.append(link, " ", count);
    items.append(item);
  }
  list.append(heading, said, items);
};

// Whether a version a draft holds (`drafted`) stays out of a pass (ADR
// 0018): one commented on, or judged needs change.
const held = (drafted) => Boolean(drafted && (drafted.comments.length || drafted.verdict === "needs_change"));
// A version's key in a draft.
const draftKey = ({ image, version }) => `${image}:${version}`;
// A card passed in one press (ADR 0018): each of `passes` that `draft`, the
// review being written, neither comments on nor judges needs change,
// passed in one review of no batch, which files no issue; those it does
// stay in it as needs change. What went wrong is said in `said`. Answers
// the review, what was passed and held, and the states passed; none when
// it was refused.
const pressPass = async (draft, passes, name, said) => {
  const shown = passes.map((pass) => ({ ...pass, drafted: draft.images[draftKey(pass)] }));
  const holding = shown.filter(({ drafted }) => held(drafted));
  const passed = shown.filter(({ drafted }) => !held(drafted));
  let review = null;
  if (passed.length) {
    const images = passed.map(({ image, version }) => ({ image, version, verdict: "pass", comments: [] }));
    const request = { command: "submit", review: { batch: null, summary: "", images } };
    if (!(await post("/api/submit", request, said, `${name}: not passed`, (answer) => (review = answer.review)))) return null;
  }
  for (const { drafted } of holding) drafted.verdict = "needs_change";
  for (const pass of passed) delete draft.images[draftKey(pass)];
  // A state is passed once none of its pictures stays.
  const states = new Set(passed.map(({ state }) => state));
  for (const { state } of holding) states.delete(state);
  return { review, passed, held: holding, states };
};
// A press undone (`lightbox undo`): what it passed waits again, and a
// verdict drafted before is drafted again; whether it was taken.
const undoPass = async (draft, { review, passed }, said) => {
  if (!(await post("/api/undo", { command: "undo", review }, said, "not undone"))) return false;
  for (const pass of passed) if (pass.drafted) draft.images[draftKey(pass)] ??= pass.drafted;
  return true;
};

// A comment being written, in a form of its own: Enter or Save gives its
// words to `keep`, Escape or Cancel calls `leave`; `extra`, buttons after
// those.
const writer = ({ className, text, label, placeholder = "", keep, leave, extra = [] }) => {
  const form = element("form", className);
  const field = element("textarea");
  field.name = "text";
  field.rows = 3;
  field.value = text;
  field.placeholder = placeholder;
  field.setAttribute("aria-label", label);
  const actions = element("p");
  const cancel = button("Cancel");
  actions.append(button("Save", "submit"), cancel, ...extra);
  form.append(field, actions);
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    keep(field.value.trim());
  });
  cancel.addEventListener("click", leave);
  field.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      event.preventDefault();
      leave();
    } else if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      keep(field.value.trim());
    }
  });
  return { form, field };
};

// A version to comment on (`area`, web.rs `about`'s data on it: a
// comparison page's, an inbox's each, the desk's picture): a drag a region
// and a click a point, in the image's own pixels at whatever scale it is
// shown; each comment written in a box beside its mark, never a browser
// dialog. `comments()` are its comments in the draft, `add` keeps a new
// one, and `saved` is told of each change: the number of the comment
// written, none when one was removed or nothing written. Answers what
// draws its marks. What it listens to on the document ends once the area
// has left it.
const annotate = (area, { comments, add, saved }) => {
  const width = Number(area.dataset.width);
  const height = Number(area.dataset.height);
  const picture = area.querySelector("img");
  const ending = new AbortController();
  const gone = () => {
    if (area.isConnected) return false;
    ending.abort();
    return true;
  };
  // A press that moves less than this many screen pixels is a click.
  const still = 4;
  const pixel = (event) => {
    const box = picture.getBoundingClientRect();
    const x = Math.floor(((event.clientX - box.left) / box.width) * width);
    const y = Math.floor(((event.clientY - box.top) / box.height) * height);
    return [Math.min(Math.max(x, 0), width - 1), Math.min(Math.max(y, 0), height - 1)];
  };
  const region = ([x0, y0], [x1, y1]) => ({
    shape: "region",
    x: Math.min(x0, x1),
    y: Math.min(y0, y1),
    width: Math.abs(x1 - x0) + 1,
    height: Math.abs(y1 - y0) + 1,
  });
  const percent = (part, whole) => `${(part * 100) / whole}%`;
  const place = (mark, geometry) => {
    mark.style.left = percent(geometry.x, width);
    mark.style.top = percent(geometry.y, height);
    mark.style.width = geometry.shape === "region" ? percent(geometry.width, width) : "";
    mark.style.height = geometry.shape === "region" ? percent(geometry.height, height) : "";
  };

  // The comment being written: its form, its mark's geometry, the index
  // of the comment edited (null for a new one), and the mark drawn for a
  // new one.
  let open = null;
  const close = () => {
    open?.form.remove();
    open?.live?.remove();
    open = null;
  };
  // The written text kept (a new comment, or an edit), the form closed;
  // nothing typed (or nothing changed) only closes it.
  const commit = (text = open.form.elements.text.value.trim()) => {
    const { index } = open;
    const changed = text && text !== open.text;
    if (changed && index === null) add({ geometry: open.geometry, text });
    else if (changed) comments()[index].text = text;
    close();
    saved(changed ? (index === null ? comments().length : index + 1) : null);
  };
  // The form beside its mark: under it, else over it, else at the
  // picture's foot, and never past the picture's sides.
  const position = () => {
    if (!open) return;
    const { form, geometry } = open;
    const gap = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--space-2"));
    const across = picture.clientWidth / width;
    const down = picture.clientHeight / height;
    const left = geometry.x * across;
    const top = geometry.y * down;
    const bottom = top + (geometry.height ?? 0) * down;
    let at = bottom + gap;
    if (at + form.offsetHeight > picture.clientHeight) at = top - gap - form.offsetHeight;
    if (at < 0) at = Math.max(0, picture.clientHeight - form.offsetHeight);
    form.style.left = `${Math.max(0, Math.min(left, picture.clientWidth - form.offsetWidth))}px`;
    form.style.top = `${at}px`;
  };
  const resized = new ResizeObserver(position);
  resized.observe(picture);
  ending.signal.addEventListener("abort", () => resized.disconnect());
  const compose = (geometry, index, live = null) => {
    close();
    const text = index === null ? "" : comments()[index].text;
    const extra = [];
    if (index !== null) {
      const remove = button("Remove");
      remove.addEventListener("click", () => {
        comments().splice(index, 1);
        close();
        saved(null);
      });
      extra.push(remove);
    }
    const placeholder = geometry.shape === "point" ? "A comment on this point" : "A comment on this region";
    const { form, field } = writer({ className: "composer", text, label: placeholder, placeholder, keep: commit, leave: close, extra });
    area.append(form);
    open = { form, geometry, index, text, live };
    position();
    field.focus();
  };
  // A press outside the form ends it: what was typed is kept, an empty
  // one is discarded.
  document.addEventListener(
    "pointerdown",
    (event) => {
      if (!gone() && open && !open.form.contains(event.target)) commit();
    },
    { capture: true, signal: ending.signal },
  );

  // A drag: the pointer held by the image from its press, so a release
  // anywhere ends it, its box drawn as it moves.
  let drag = null;
  const moved = (event) => Math.hypot(event.clientX - drag.x, event.clientY - drag.y) >= still;
  const abandon = () => {
    drag?.live.remove();
    drag = null;
  };
  area.addEventListener("pointerdown", (event) => {
    if (event.target !== picture || event.button !== 0) return;
    event.preventDefault();
    area.setPointerCapture(event.pointerId);
    const live = element("span", "mark live region");
    drag = { id: event.pointerId, from: pixel(event), x: event.clientX, y: event.clientY, live, far: false };
  });
  area.addEventListener("pointermove", (event) => {
    if (drag?.id !== event.pointerId) return;
    drag.far ||= moved(event);
    if (!drag.far) return;
    place(drag.live, region(drag.from, pixel(event)));
    if (!drag.live.isConnected) area.append(drag.live);
  });
  area.addEventListener("pointerup", (event) => {
    if (drag?.id !== event.pointerId) return;
    const { from, live } = drag;
    const geometry = drag.far || moved(event) ? region(from, pixel(event)) : { shape: "point", x: from[0], y: from[1] };
    drag = null;
    live.className = `mark live ${geometry.shape}`;
    live.textContent = geometry.shape === "point" ? "+" : "";
    place(live, geometry);
    area.append(live);
    compose(geometry, null, live);
  });
  area.addEventListener("pointercancel", abandon);
  document.addEventListener(
    "keydown",
    (event) => {
      if (gone() || event.key !== "Escape") return;
      if (drag) {
        area.releasePointerCapture(drag.id);
        abandon();
      } else close();
    },
    { signal: ending.signal },
  );

  // Each drafted comment's mark, numbered; its number opens it again.
  return () => {
    for (const old of area.querySelectorAll(".mark.drafted")) old.remove();
    comments().forEach((comment, index) => {
      const { geometry } = comment;
      const mark = element("span", `mark drafted ${geometry.shape}`);
      mark.id = `draft-${area.dataset.image}-${area.dataset.version}-${index + 1}`;
      place(mark, geometry);
      const tag = button(`+${index + 1}`);
      tag.className = "tag";
      tag.setAttribute("aria-label", `Edit comment ${index + 1}`);
      tag.addEventListener("click", () => compose(geometry, index));
      mark.append(tag);
      area.append(mark);
    });
  };
};

// Where a submitted review went, in a few words.
const went = ({ review, delivery }) => {
  if (delivery.state === "delivered")
    return `review #${review}, ${delivery.issue ? `filed as ${delivery.issue}` : "taken by the agent waiting for it"}`;
  if (delivery.state === "undelivered") return `review #${review}, not delivered: ${delivery.reason}`;
  if (delivery.state === "nothing_to_act_on") return `review #${review}, nothing to act on`;
  return `review #${review}, not delivered yet`;
};

// What was not sent, said over the receipts of what was.
const notSent = ({ batch, what, why }) => {
  const shown = element("article", "receipt unsent");
  const went = element("p", "went");
  went.append(element("span", "badge undelivered", "Not sent"), ` ${what}${batch === null ? "" : ` on batch #${batch}`}, still in your review.`);
  shown.append(went, element("p", "reason", why));
  return shown;
};

// `draft` sent as `lightbox submit`'s Requests: one review of each batch
// its versions were judged in, the text items in one of no batch (ADR
// 0013), each with the summary; a summary alone goes to `batch`. Each
// version leaves the draft once its review is in; one refused stays, with
// the summary, and the others are sent still. Answers what was sent, the
// versions it judged, and what was not, with why.
const sendDraft = async (draft, batch) => {
  const images = Object.values(draft.images).filter((one) => one.verdict || one.comments.length);
  const texts = Object.values(draft.texts).filter((one) => one.verdict);
  const reviews = new Map();
  for (const one of images) {
    if (!reviews.has(one.batch)) reviews.set(one.batch, []);
    reviews.get(one.batch).push(one);
  }
  if (texts.length && !reviews.has(null)) reviews.set(null, []);
  if (!reviews.size) reviews.set(batch, []);
  const sent = [];
  const left = [];
  const unsent = [];
  for (const [batch, judged] of reviews) {
    const review = {
      batch,
      summary: draft.summary,
      images: judged.map(({ image, version, verdict, comments }) => ({ image, version, verdict, comments })),
    };
    const items = batch === null ? texts : [];
    if (items.length) review.texts = items.map(({ text, verdict, note }) => ({ text, verdict, note }));
    const why = {};
    const taken = await post("/api/submit", { command: "submit", review }, why, "not submitted", (answer) => sent.push(answer));
    if (!taken) {
      unsent.push({ batch, what: words(tally({ images: judged, texts: items })) || "the summary", why: why.textContent });
      continue;
    }
    left.push(...judged);
    for (const one of judged) delete draft.images[draftKey(one)];
    for (const one of items) delete draft.texts[one.text];
    keep(draft);
  }
  if (!unsent.length) draft.summary = "";
  keep(draft);
  return { sent, left, unsent };
};

// The review panel beside a page where a project's pictures are judged
// (web.rs `panel`): the project's draft as records, added the moment each
// is saved, what is not sent, the summary and the submit button.
const reviewing = (panel) => {
  const project = Number(panel.dataset.project);
  let draft = drafted(project, panel.dataset.name);
  draft.name = panel.dataset.name;
  const save = () => keep(draft);
  // A comparison opened from a batch (`?batch=<id>`) judges in that batch.
  const opened = Number(new URLSearchParams(location.search).get("batch")) || null;
  const id = ({ image, version }) => `${image}:${version}`;
  // The draft's entry for the version an element of the page describes
  // (web.rs `about`), made when `make`.
  const entry = (from, make = false) => {
    const about = from.dataset;
    const known = draft.images[id(about)];
    if (known || !make) return known;
    return (draft.images[id(about)] = {
      image: Number(about.image),
      version: Number(about.version),
      verdict: null,
      comments: [],
      batch: opened ?? Number(about.batch),
      path: about.path,
      sha256: about.sha256,
      width: Number(about.width),
      height: Number(about.height),
    });
  };

  // Every change redraws the page's marks, verdicts and the panel; the
  // record `fresh` names, just saved, is scrolled into view and marked.
  const draws = [];
  const refresh = (fresh = null) => {
    save();
    for (const select of document.querySelectorAll("select.verdict")) select.value = entry(select)?.verdict ?? "";
    for (const control of document.querySelectorAll(".text-field")) {
      const { text, field } = control.dataset;
      if (control !== document.activeElement) control.value = draft.texts[text]?.[field] ?? "";
    }
    for (const draw of draws) draw();
    records(fresh);
  };

  // On the document: a card is dealt anew in place.
  document.addEventListener("change", ({ target }) => {
    if (!target.matches("select.verdict")) return;
    const one = entry(target, true);
    one.verdict = target.value || null;
    refresh(one.verdict && `verdict ${id(one)}`);
  });
  // Each text item's verdict and note (ADR 0013), kept as a picture's is.
  for (const control of document.querySelectorAll(".text-field")) {
    const { text, field, title } = control.dataset;
    control.addEventListener("input", () => {
      const one = (draft.texts[text] ??= { text: Number(text), verdict: null, note: "", title });
      one[field] = control.value || (field === "verdict" ? null : "");
      refresh(`text ${text}`);
    });
  }
  const summary = panel.querySelector("textarea[name=summary]");
  summary.value = draft.summary;
  summary.addEventListener("input", () => {
    draft.summary = summary.value;
    save();
    counts();
  });

  // A version's page, its comment `number` aimed at.
  const page = (one, number) =>
    `/images/${one.image}/versions/${one.version}?batch=${one.batch}${number ? `#draft-${number}` : ""}`;
  // Its comment `number`'s mark: on this page, scrolled to and focused;
  // else on its version's page.
  const aim = (one, number) => {
    const mark = document.getElementById(`draft-${one.image}-${one.version}-${number}`);
    if (!mark) {
      location.href = page(one, number);
      return;
    }
    panel.classList.remove("open");
    unsentButton.setAttribute("aria-expanded", "false");
    mark.scrollIntoView({ block: "center" });
    mark.querySelector(".tag").focus({ preventScroll: true });
  };

  const list = panel.querySelector(".records ol");
  const scroller = panel.querySelector(".records");
  const start = panel.querySelector(".start");
  const unsentButton = panel.querySelector("button.unsent");
  const submitButton = panel.querySelector("button.submit");
  const edge = panel.querySelector(".edge");
  const counts = () => {
    const counting = tally(draft);
    const said = words(counting);
    unsentButton.textContent = counting.total ? `${said}, not sent yet` : "Nothing written yet";
    // What it submits, which the bar at a narrow window's foot leaves
    // to the count beside it.
    submitButton.replaceChildren("Submit ", element("span", "what", counting.total ? said : "the review"));
    edge.textContent = String(counting.total);
    edge.title = unsentButton.textContent;
    unsentButton.classList.toggle("waiting", counting.total > 0);
  };
  // A record's words, edited in place; nothing written leaves them.
  const edit = (words, done) => {
    const end = () => form.replaceWith(words);
    const keep = (text) => (text ? done(text) : end());
    const { form, field } = writer({ className: "edit", text: words.textContent, label: "The comment", keep, leave: end });
    words.replaceWith(form);
    field.focus();
  };
  // The choice of a verdict, of a picture (`image`) or a text item
  // (`text`), as the page's own controls offer it (web.rs `panel`).
  const choices = panel.querySelector("template.verdicts").content;
  const verdictChoice = (of, value, change) => {
    const select = choices.querySelector(`[data-of=${of}]`).cloneNode(true);
    select.removeAttribute("data-of");
    select.value = value ?? "";
    select.addEventListener("change", () => change(select.value || null));
    return select;
  };
  const records = (fresh) => {
    list.replaceChildren();
    for (const one of Object.values(draft.images)) {
      const group = element("li", "image");
      const head = element("p", "record-head");
      const link = element("a", "path", `${one.path ?? `image ${one.image}`} v${one.version}`);
      link.href = page(one);
      head.append(link, element("span", "quiet", ` batch #${one.batch}`));
      group.append(head);
      if (one.verdict) {
        const record = element("div", "record verdict");
        record.dataset.record = `verdict ${id(one)}`;
        if (!one.comments.length) record.append(crop(one, null));
        const label = element("label", "", "Verdict ");
        label.append(
          verdictChoice("image", one.verdict, (verdict) => {
            one.verdict = verdict;
            refresh();
          }),
        );
        record.append(label);
        group.append(record);
      }
      const comments = element("ol");
      one.comments.forEach((comment, index) => {
        const number = index + 1;
        const record = element("li", "record");
        record.dataset.record = `comment ${id(one)} ${number}`;
        const go = button("");
        go.className = "go";
        go.setAttribute("aria-label", `Go to comment +${number} on ${one.path}`);
        go.append(crop(one, comment.geometry), element("span", "number", `+${number}`));
        go.addEventListener("click", () => aim(one, number));
        const said = element("p", "words", comment.text);
        const actions = element("p", "actions");
        const change = button("Edit");
        change.addEventListener("click", () =>
          edit(said, (text) => {
            comment.text = text;
            refresh(record.dataset.record);
          }),
        );
        const remove = button("Remove");
        remove.addEventListener("click", () => {
          one.comments.splice(index, 1);
          refresh();
        });
        actions.append(change, remove);
        record.append(go, said, actions);
        comments.append(record);
      });
      if (one.comments.length) group.append(comments);
      list.append(group);
    }
    for (const one of Object.values(draft.texts)) {
      const record = element("li", "record text");
      record.dataset.record = `text ${one.text}`;
      const label = element("label", "", "Verdict ");
      label.append(
        verdictChoice("text", one.verdict, (verdict) => {
          one.verdict = verdict;
          refresh();
        }),
      );
      const note = element("p", "words", one.note);
      const actions = element("p", "actions");
      const remove = button("Remove");
      remove.addEventListener("click", () => {
        delete draft.texts[one.text];
        refresh();
      });
      actions.append(remove);
      record.append(element("p", "record-head", one.title ?? `text item #${one.text}`), label, note, actions);
      list.append(record);
    }
    start.hidden = list.children.length > 0;
    counts();
    if (!fresh) return;
    const record = list.querySelector(`[data-record="${fresh}"]`);
    if (!record) return;
    record.classList.add("fresh");
    // Scrolled within the panel only, never the page.
    const frame = scroller.getBoundingClientRect();
    const box = record.getBoundingClientRect();
    if (box.bottom > frame.bottom) scroller.scrollTop += box.bottom - frame.bottom;
    if (box.top < frame.top) scroller.scrollTop += box.top - frame.top;
  };

  // Folded to a narrow edge that still shows the count; the choice kept
  // in this browser. On a narrow window the panel is a bar at the foot,
  // its count opening it as a sheet.
  const fold = panel.querySelector("button.fold");
  const folding = (folded) => {
    document.body.classList.toggle("folded", folded);
    fold.setAttribute("aria-expanded", String(!folded));
    fold.setAttribute("aria-label", folded ? "Unfold the review" : "Fold the review");
    fold.textContent = folded ? "Unfold" : "Fold";
  };
  folding(kept.get("lightbox-panel-folded") === true);
  fold.addEventListener("click", () => {
    const folded = !document.body.classList.contains("folded");
    folding(folded);
    kept.set("lightbox-panel-folded", folded);
  });
  unsentButton.addEventListener("click", () => {
    const open = panel.classList.toggle("open");
    unsentButton.setAttribute("aria-expanded", String(open));
  });

  // Each version to comment on (a comparison page's one, an inbox's
  // each): a record in the panel once saved.
  for (const area of document.querySelectorAll(".annotate")) {
    draws.push(
      annotate(area, {
        comments: () => entry(area)?.comments ?? [],
        add: (comment) => entry(area, true).comments.push(comment),
        saved: (number) => refresh(number && `comment ${id(area.dataset)} ${number}`),
      }),
    );
  }


  // A card looked through (ADR 0018): each version the page showed on it
  // passed at once, in one review of no batch, which files no issue. One
  // this review comments on, or judges needs change, stays in it as needs
  // change, and the card stays for it. A line in the card's place says
  // what was passed, with Undo.
  const look = async (pressed) => {
    const card = pressed.closest("details.card");
    const { key } = card.dataset;
    const { name, one, passes } = pressed.dataset;
    const line = element("div", "passed");
    const said = element("p");
    said.setAttribute("role", "status");
    line.append(said);
    pressed.disabled = true;
    const done = await pressPass(draft, JSON.parse(passes), name, said);
    if (!done) {
      card.querySelector(":scope > .passed")?.remove();
      card.querySelector("summary").after(line);
      card.open = true;
      pressed.disabled = false;
      return;
    }
    save();
    const { states, passed, held } = done;
    const what = states.size ? counted(states.size, one) : passed.length ? counted(passed.length, "picture") : "nothing";
    said.append(element("b", "", name), `: ${what} passed`);
    if (held.length) said.append(`; ${counted(held.length, "picture")} in your review, to submit as needs change`);
    card.before(line);
    // Not reached, the card leaves: what it passed is in.
    await deal([key]).catch(() => card.remove());
    refresh();
    if (done.review === null) return;
    const undo = button("Undo");
    const failed = element("output");
    line.append(undo, failed);
    undo.focus({ preventScroll: true });
    undo.addEventListener("click", async () => {
      undo.disabled = true;
      if (!(await undoPass(draft, done, failed))) {
        undo.disabled = false;
        return;
      }
      save();
      await deal([key], () => line).catch(() => location.reload());
      refresh();
      cardOf(document, key)?.querySelector("button.looked").focus({ preventScroll: true });
    });
  };
  document.addEventListener("click", (event) => {
    const button = event.target.closest("button.looked");
    if (!button) return;
    // The card's summary is not pressed with it.
    event.preventDefault();
    look(button);
  });


  // The cards that show one of the versions `judged`, dealt anew: one
  // nothing waits on leaves. Not reached, they stay as they were.
  const recard = async (judged) => {
    const sent = new Set(judged.map(id));
    const holds = (card) => [...card.querySelectorAll("select.verdict")].some((select) => sent.has(id(select.dataset)));
    const cards = [...document.querySelectorAll("details.card")].filter(holds);
    if (!cards.length) return;
    try {
      await deal(cards.map((card) => card.dataset.key));
      refresh();
    } catch {}
  };

  // Submitted as the draft is sent (`sendDraft`); a summary alone goes to
  // the page's batch (an inbox's newest waiting). What was sent is then
  // shown over the page.
  const said = panel.querySelector("output.said");
  submitButton.addEventListener("click", async () => {
    if (!tally(draft).total && !draft.summary.trim()) {
      said.textContent = "Write a summary, or give a picture or a text item a verdict, or a picture a comment.";
      return;
    }
    const batches = [...document.querySelectorAll("main [data-batch]")].map((one) => Number(one.dataset.batch));
    const batch = Number(panel.dataset.batch) || (batches.length ? Math.max(...batches) : null);
    said.textContent = "Submitting…";
    submitButton.disabled = true;
    const { sent, left, unsent } = await sendDraft(draft, batch);
    submitButton.disabled = false;
    if (!unsent.length) summary.value = "";
    refresh();
    said.textContent = [
      ...(sent.length ? [`Submitted: ${sent.map(went).join("; ")}.`] : []),
      ...unsent.map(({ what, why }) => `Not sent, ${what}: ${why}`),
    ].join(" ");
    if (!sent.length) return;
    relist();
    recard(left);
    await showReceipts(sent.map(({ review }) => review), unsent.map(notSent));
  });


  // The draft changed in another tab of this browser: taken as it is now.
  addEventListener("storage", (event) => {
    if (event.key !== DRAFT + project) return;
    draft = drafted(project, panel.dataset.name);
    if (summary !== document.activeElement) summary.value = draft.summary;
    refresh();
  });

  refresh();
  // A record chosen on another page: its mark aimed at here.
  const aimed = /^#draft-(\d+)$/.exec(location.hash);
  const area = document.querySelector(".annotate");
  if (aimed && area) aim(entry(area) ?? {}, Number(aimed[1]));
};

migrate().finally(() => {
  const panel = document.querySelector("aside#review");
  if (panel) reviewing(panel);
  const list = document.querySelector("#unsent");
  if (list) unsent(list);
});
