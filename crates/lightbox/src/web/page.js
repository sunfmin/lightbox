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

for (const canvas of document.querySelectorAll("canvas[data-new]")) overlay(canvas);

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
  const still = document.querySelectorAll(`button.deliver[data-review="${review}"] + output`);
  for (const one of still) one.textContent = "Still not delivered.";
  // Gone from a list of those not delivered: its receipt says where it went.
  if (!shown && !document.querySelector(`#reviews a[href="/reviews/${review}"]`)) await showReceipts([review]);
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

// What this browser keeps: a key's JSON, nothing when it holds none or
// storage is closed to the page; a write that fails is lost quietly.
const kept = {
  get(key) {
    try {
      return JSON.parse(localStorage.getItem(key));
    } catch {
      return null;
    }
  },
  set(key, value) {
    try {
      localStorage.setItem(key, JSON.stringify(value));
    } catch {}
  },
  remove(key) {
    try {
      localStorage.removeItem(key);
    } catch {}
  },
  keys() {
    try {
      return Object.keys(localStorage);
    } catch {
      return [];
    }
  },
};

// The review being written: one draft per project, whatever page it was
// written on, kept in this browser until it is submitted. Each version in
// it keeps the batch it was judged in, its review's, and what the column
// shows of it (its title, path, picture and size); each text item its title.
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
          Object.assign(into, { path: shown.path, title: shown.title, sha256: version.sha256, width: version.width, height: version.height });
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
// the page has room for it (the project list): how many of what, each
// linked to the desk at its project, whose column sends it.
const unsent = (list) => {
  const drafts = kept
    .keys()
    .filter((key) => key.startsWith(DRAFT))
    .map((key) => drafted(Number(key.slice(DRAFT.length))))
    .filter((draft) => tally(draft).total || draft.summary.trim());
  if (!drafts.length) return;
  const heading = document.createElement("h2");
  heading.textContent = "Not sent yet";
  const items = document.createElement("ul");
  for (const draft of drafts) {
    const item = document.createElement("li");
    const link = document.createElement("a");
    link.href = `/?project=${draft.project}`;
    link.textContent = draft.name;
    const counts = tally(draft);
    const count = document.createElement("span");
    count.className = "badge unsent";
    count.textContent = counts.total ? `${words(counts)}, not sent yet` : "a summary, not sent yet";
    item.append(link, " ", count);
    items.append(item);
  }
  list.append(heading, items);
};

// Whether a version a draft holds (`drafted`) stays out of a pass (ADR
// 0018): one commented on, or judged needs change.
const held = (drafted) => Boolean(drafted && (drafted.comments.length || drafted.verdict === "needs_change"));
// A version's key in a draft.
const draftKey = ({ image, version }) => `${image}:${version}`;
// The comparison page of a version a draft holds, its comment `number`
// aimed at.
const comparisonOf = (one, number) =>
  `/images/${one.image}/versions/${one.version}?batch=${one.batch}${number ? `#draft-${number}` : ""}`;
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
// comparison page's, the desk's picture): a drag a region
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
// the summary, and the others are sent still. Answers the reviews sent,
// the versions and the text items they judged, and what was not sent, with
// why.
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
  const done = { images: [], texts: [] };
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
    done.images.push(...judged);
    done.texts.push(...items);
    for (const one of judged) delete draft.images[draftKey(one)];
    for (const one of items) delete draft.texts[one.text];
    keep(draft);
  }
  if (!unsent.length) {
    draft.summary = "";
    delete draft.batch;
  }
  keep(draft);
  return { sent, ...done, unsent };
};

// The verdicts' names, as their buttons say them.
const verdictSaid = { pass: "Pass", needs_change: "Needs change", accept: "Accept", ignore: "Ignore" };
// The one a record offers in a verdict's place.
const instead = { pass: "needs_change", needs_change: "pass", accept: "ignore", ignore: "accept" };
// A text item's record, named as a version's are: `comment <version> <n>`
// and `verdict <version>`.
const textKey = (id) => `text ${id}`;

// What `draft` keeps of the version `about` describes (image, version,
// batch, path, title, sha256, width, height), made where it has none.
const entry = (draft, about) => (draft.images[draftKey(about)] ??= { ...about, verdict: null, comments: [] });

// The review column (ADR 0014) beside a page where pictures are judged, the
// same on each: there only while a draft holds anything, every project's by
// project. Each comment is a record, its crop numbered as its mark, its
// words and what its picture is called, to go back to, edit or remove; a
// verdict on a picture not commented on, or a pass of one that is, and a
// text item judged, a record too. A project's summary is folded behind "Add
// a summary"; one button, always in view, sends it all. The page gives
//
// - `names`, its projects' short names by id;
// - `title(one)`, what it calls a version, none where it does not know it;
// - `aim(one, number)`, which goes to a version, its comment `number`'s mark
//   focused; `reread(draft, one)`, to a text item;
// - `home(project)`, the batch a summary alone is of;
// - `redraw(moved)`, called once a draft changed, `moved` when the column
//   came, went or folded, so the room beside it is another;
// - `sent(done)`, called with what each send judged and its reviews.
const reviewing = ({ names, title = () => null, aim, reread, home, redraw, sent = () => {} }) => {
  // Every project's draft this browser keeps.
  const drafts = new Map();
  const draftOf = (project) => {
    if (!drafts.has(project)) drafts.set(project, drafted(project, names.get(project)));
    return drafts.get(project);
  };
  for (const key of kept.keys()) if (key.startsWith(DRAFT)) draftOf(Number(key.slice(DRAFT.length)));
  // The project whose summary is being started, nothing else written.
  let starting = null;
  const holds = (draft) => tally(draft).total || draft.summary.trim();
  const shown = () => [...drafts.values()].filter((draft) => holds(draft) || draft.project === starting);

  const column = element("aside");
  column.id = "review";
  column.setAttribute("aria-label", "Your review");
  column.hidden = true;
  // What is not sent, counted: on a narrow window, where the column is a
  // bar at the foot, it opens the sheet.
  const unsent = button("");
  unsent.className = "unsent";
  const open = (opened) => {
    column.classList.toggle("open", opened);
    unsent.setAttribute("aria-expanded", String(opened));
  };
  open(false);
  unsent.addEventListener("click", () => open(!column.classList.contains("open")));
  // Folded to a narrow edge that still shows the count; kept in this browser.
  const FOLDED = "lightbox-panel-folded";
  const fold = button("");
  fold.className = "fold";
  const folding = (folded) => {
    document.body.classList.toggle("folded", folded);
    fold.setAttribute("aria-expanded", String(!folded));
    fold.setAttribute("aria-label", folded ? "Unfold the review" : "Fold the review");
    fold.textContent = folded ? "Unfold" : "Fold";
  };
  folding(kept.get(FOLDED) === true);
  fold.addEventListener("click", () => {
    const folded = !document.body.classList.contains("folded");
    folding(folded);
    kept.set(FOLDED, folded);
    redraw(true);
  });
  const header = element("header");
  const heading = element("h2");
  heading.append(unsent);
  header.append(heading, fold);
  const records = element("div", "records");
  const sendButton = button("Send");
  sendButton.className = "submit";
  const said = element("output", "said");
  const foot = element("footer");
  foot.append(sendButton, said);
  column.append(header, records, foot);
  document.querySelector("main").after(column);
  // Why each project's last send failed, said under it until it is sent.
  const failed = new Map();

  const counts = () => {
    const total = { comments: 0, verdicts: 0, texts: 0 };
    const all = shown();
    for (const one of all.map(tally)) for (const name of Object.keys(total)) total[name] += one[name];
    const what = words(total) || (all.length > 1 ? "the summaries" : "the summary");
    unsent.textContent = `${what[0].toUpperCase()}${what.slice(1)}, not sent yet`;
    // What it sends, which the bar at a narrow window's foot leaves to the
    // count beside it.
    sendButton.replaceChildren("Send ", element("span", "what", what));
  };

  const acting = (text, act) => {
    const made = button(text);
    made.addEventListener("click", act);
    return made;
  };
  // A way back to what a record is of: `shows` of it, or its name.
  const back = (shows, label, go) => {
    const made = acting("", () => {
      open(false);
      go();
    });
    made.className = "go";
    if (label) made.setAttribute("aria-label", label);
    made.append(...shows);
    return made;
  };
  const record = (key, shows, words, where, actions) => {
    const made = element("li", "record");
    made.dataset.record = key;
    const acts = element("p", "actions");
    acts.append(...actions);
    made.append(shows, words, element("p", "quiet where", where), acts);
    return made;
  };
  // A record's words, edited in place; nothing written leaves them.
  const edit = (words, done) => {
    const end = () => form.replaceWith(words);
    const keep = (text) => (text ? done(text) : end());
    const { form, field } = writer({ className: "edit", text: words.textContent, label: "The comment", keep, leave: end });
    words.replaceWith(form);
    field.focus();
  };
  const imageRecords = (draft, one) => {
    const name = title(one) ?? one.title ?? one.path ?? `image ${one.image}`;
    const id = draftKey(one);
    const made = one.comments.map((comment, index) => {
      const number = index + 1;
      const key = `comment ${id} ${number}`;
      const said = element("p", "words", comment.text);
      const change = acting("Edit", () =>
        edit(said, (text) => {
          comment.text = text;
          changed(draft, key);
        }),
      );
      const remove = acting("Remove", () => {
        one.comments.splice(index, 1);
        changed(draft);
      });
      const shows = [crop(one, comment.geometry), element("span", "number", `+${number}`)];
      return record(key, back(shows, `Go to comment +${number} on ${name}`, () => aim(one, number)), said, name, [change, remove]);
    });
    // A comment is sent as needs change: only a pass beside one is said.
    if (one.verdict && (!made.length || one.verdict === "pass"))
      made.push(
        record(`verdict ${id}`, back([crop(one, null)], `Go to ${name}`, () => aim(one, 0)), judgedAs(one), name, judging(draft, one, `verdict ${id}`, () => (one.verdict = null))),
      );
    return made;
  };
  const textRecord = (draft, one) => {
    const said = judgedAs(one);
    said.append(" ", one.note);
    if (one.verdict === "ignore" && !one.note.trim()) said.append(element("span", "reason", "Say why: an ignore needs it"));
    const key = textKey(one.text);
    const shows = back([one.title ?? `text item #${one.text}`], null, () => reread(draft, one));
    const made = record(key, shows, said, "", judging(draft, one, key, () => delete draft.texts[one.text]));
    made.classList.add("text");
    return made;
  };
  const judgedAs = ({ verdict }) => {
    const said = element("p", "words");
    if (verdict) said.append(element("span", `badge ${verdict}`, verdictSaid[verdict]));
    return said;
  };
  // What is done with a verdict: the other given, or it is removed.
  const judging = (draft, one, key, remove) => {
    const other = instead[one.verdict];
    const turn = () => {
      one.verdict = other;
      changed(draft, key);
    };
    const gone = () => {
      remove();
      changed(draft);
    };
    return [...(other ? [acting(`${verdictSaid[other]} instead`, turn)] : []), acting("Remove", gone)];
  };
  const drafting = (draft) => {
    const section = element("section", "drafted");
    section.dataset.project = draft.project;
    const link = element("a", "", draft.name);
    link.href = `/projects/${draft.project}`;
    const named = element("h3");
    named.append(link);
    section.append(named);
    for (const why of failed.get(draft.project) ?? []) section.append(element("p", "reason", `Not sent: ${why}`));
    const list = element("ol");
    list.append(
      ...Object.values(draft.images).flatMap((one) => imageRecords(draft, one)),
      ...Object.values(draft.texts).map((one) => textRecord(draft, one)),
    );
    const folded = element("details", "summary");
    folded.open = Boolean(draft.summary.trim()) || draft.project === starting;
    const field = element("textarea");
    Object.assign(field, { name: "summary", rows: 3, value: draft.summary, placeholder: `What ${draft.name} should know of it all` });
    field.setAttribute("aria-label", `${draft.name}'s summary`);
    field.addEventListener("input", () => {
      draft.summary = field.value;
      // The batch it is of, should it be sent alone, from any page.
      draft.batch = home(draft.project) ?? draft.batch;
      keep(draft);
      counts();
    });
    // One started and left empty goes, the column with it.
    field.addEventListener("blur", () => {
      if (starting !== draft.project || holds(draft)) return;
      starting = null;
      if (!shown().length) redraw(gather());
    });
    folded.append(element("summary", "", "Add a summary"), field);
    section.append(list, folded);
    return section;
  };

  // The column drawn anew, the record `fresh`, just saved, marked and in
  // view: whether it came or went.
  const gather = (fresh = null) => {
    const all = shown();
    const was = !column.hidden;
    column.hidden = !all.length;
    document.body.classList.toggle("noting", all.length > 0);
    records.replaceChildren(...all.map(drafting));
    if (all.length) counts();
    else open(false);
    const saved = fresh && records.querySelector(`[data-record="${fresh}"]`);
    if (saved) {
      saved.classList.add("fresh");
      // Scrolled within the column only, never the page.
      const frame = records.getBoundingClientRect();
      const box = saved.getBoundingClientRect();
      if (box.bottom > frame.bottom) records.scrollTop += box.bottom - frame.bottom;
      if (box.top < frame.top) records.scrollTop += box.top - frame.top;
    }
    return was !== all.length > 0;
  };
  const changed = (draft, fresh = null) => {
    keep(draft);
    redraw(gather(fresh));
  };

  // Every draft sent (`sendDraft`), a comment meaning needs change. What
  // one project fails to send stays, with why; the receipts of what was
  // sent open over the page.
  sendButton.addEventListener("click", async () => {
    sendButton.disabled = true;
    said.textContent = "Sending…";
    const reviews = [];
    const left = [];
    failed.clear();
    for (const draft of [...drafts.values()].filter(holds)) {
      for (const one of Object.values(draft.images)) if (one.comments.length && !one.verdict) one.verdict = "needs_change";
      const done = await sendDraft(draft, draft.batch ?? home(draft.project));
      reviews.push(...done.sent.map(({ review }) => review));
      left.push(...done.unsent.map((one) => ({ ...one, what: `${one.what} of ${draft.name}` })));
      if (done.unsent.length) failed.set(draft.project, done.unsent.map(({ why }) => why));
      sent(done);
    }
    starting = null;
    sendButton.disabled = false;
    said.textContent = left.length ? `${counted(left.length, "review")} not sent, still here.` : "";
    redraw(gather());
    if (!reviews.length) return;
    relist();
    await showReceipts(reviews, left.map(notSent));
  });
  // A draft changed in another tab of this browser: taken as it is now.
  addEventListener("storage", (event) => {
    if (!event.key?.startsWith(DRAFT)) return;
    const project = Number(event.key.slice(DRAFT.length));
    drafts.delete(project);
    draftOf(project);
    redraw(gather());
  });

  // `project`'s summary, to be written with or without a record.
  const summarize = (project) => {
    draftOf(project);
    starting = project;
    folding(false);
    redraw(gather());
    open(true);
    records.querySelector(`[data-project="${project}"] textarea[name=summary]`).focus();
  };
  // `area` made to take comments on the version of `project` that `about`
  // describes: what draws its marks.
  const commented = (area, project, about) =>
    annotate(area, {
      comments: () => draftOf(project).images[draftKey(about)]?.comments ?? [],
      add: (comment) => entry(draftOf(project), about).comments.push(comment),
      saved: (number) => changed(draftOf(project), number && `comment ${draftKey(about)} ${number}`),
    });
  return { draftOf, gather, changed, summarize, commented };
};

// A batch's page or a comparison, judged in place: its verdicts' buttons,
// the version to comment on, and the review column, which `start`, the
// button that writes the summary (web.rs `summarize`), names the project and
// the batch of.
const judge = (start) => {
  const project = Number(start.dataset.project);
  // A comparison opened from a batch (`?batch=<id>`) judges in that batch.
  const opened = Number(new URLSearchParams(location.search).get("batch")) || null;
  const draft = () => column.draftOf(project);
  // The version an element of the page describes (web.rs `about`).
  const described = ({ dataset: { image, version, batch, path, title, sha256, width, height } }) => ({
    image: Number(image),
    version: Number(version),
    batch: opened ?? Number(batch),
    path,
    title,
    sha256,
    width: Number(width),
    height: Number(height),
  });
  // A version's comment `number`'s mark on this page, scrolled to and
  // focused; else its own page, aimed at it there.
  const aim = (one, number) => {
    const mark = document.getElementById(`draft-${one.image}-${one.version}-${number}`);
    if (!mark) {
      location.href = comparisonOf(one, number);
      return;
    }
    mark.scrollIntoView({ block: "center" });
    mark.querySelector(".tag").focus({ preventScroll: true });
  };
  const draws = [];
  const redraw = () => {
    for (const draw of draws) draw();
  };
  const column = reviewing({
    names: new Map([[project, start.dataset.name]]),
    aim,
    reread: ({ project }) => (location.href = `/?project=${project}&card=texts`),
    home: (id) => (id === project ? Number(start.dataset.batch) : null),
    redraw,
  });
  start.addEventListener("click", () => column.summarize(project));

  for (const choice of document.querySelectorAll(".verdicts[data-image]")) {
    for (const pressed of choice.querySelectorAll("button")) {
      const { verdict } = pressed.dataset;
      const given = () => draft().images[draftKey(choice.dataset)]?.verdict === verdict;
      pressed.addEventListener("click", () => {
        const one = entry(draft(), described(choice));
        one.verdict = given() ? null : verdict;
        column.changed(draft(), one.verdict && `verdict ${draftKey(one)}`);
      });
      draws.push(() => pressed.setAttribute("aria-pressed", String(given())));
    }
  }
  const area = document.querySelector(".annotate");
  if (area) draws.push(column.commented(area, project, described(area)));
  column.gather();
  redraw();
  // A record chosen on another page: its mark aimed at here.
  const aimed = /^#draft-(\d+)$/.exec(location.hash);
  const held = aimed && area && draft().images[draftKey(area.dataset)];
  if (held) aim(held, Number(aimed[1]));
};

// The way back to the desk: to the card last open there in this tab, which
// the desk keeps as its address and name.
const CAME = "lightbox-came-from";
const way = document.querySelector(".bar .back");
if (way) {
  try {
    const { address, name } = JSON.parse(sessionStorage.getItem(CAME)) ?? {};
    if (address) {
      way.href = address;
      way.textContent = `Back to ${name}`;
    }
  } catch {}
}

migrate().finally(() => {
  const start = document.querySelector("button.summarize");
  if (start) judge(start);
  const list = document.querySelector("#unsent");
  if (list) unsent(list);
});
