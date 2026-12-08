// PROTOTYPE. What all three layouts share: the rules of alignment, where the
// person is, and the parts beside a picture. Nothing is saved or sent.
export const h = (tag, props = {}, ...kids) => {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(props ?? {})) {
    if (v == null || v === false) continue;
    if (k.startsWith("on")) el.addEventListener(k.slice(2), v); else if (k === "style") Object.assign(el.style, v); else el.setAttribute(k, v === true ? "" : v);
  }
  el.append(...kids.flat(9).filter((x) => x != null && x !== false)); return el;
};
export const P = await (await fetch("/data.json")).json();
const q = new URLSearchParams(location.search), num = (k) => Number(q.get(k)) || 0;
export const S = { variant: (q.get("variant") ?? "A").toUpperCase(), p: Math.max(0, P.findIndex((p) => p.name === (q.get("project") ?? "lightbox"))), c: -1, s: num("step"), x: num("state"), v: 0,
  width: q.get("width") ?? "wide", look: q.get("look") ?? "light", two: false, cmp: null, base: null, menu: q.get("menu"), batch: q.get("batch") === "1", open: q.get("open") === "1", view: q.get("view"), folds: new Set(), gone: null, pen: null, places: {}, counted: new Map(), order: {} };
export const plural = (n, w) => `${n} ${w}${n === 1 ? "" : "s"}`;

// --- width and appearance: one of each, chosen at the top
const WIDE = { wide: "wide", desk: "wide", narrow: "narrow", phone: "narrow" };
const of = (x) => { const t = x.variant.split(", "); return { width: t.map((k) => WIDE[k]).find(Boolean), look: t.find((k) => k === "light" || k === "dark") }; };
const fits = (x) => { const o = of(x); return (!o.width || o.width === S.width) && (!o.look || o.look === S.look); };
export const shown = (st) => { const f = st.pics.filter(fits); return f.length ? f : st.pics.slice(0, 1); };
export const only = (x) => { if (!x || fits(x)) return null; const o = of(x); return "Only in " + [o.width !== S.width && o.width, o.look !== S.look && o.look].filter(Boolean).join(", "); };
const rest = (x) => x.variant.split(", ").filter((k) => !WIDE[k] && k !== "light" && k !== "dark").join(", ") || x.path.split("/").at(-1);

// --- alignment: worked out, never set by hand
export const acted = (x) => x.comments.length > 0 && x.n === 0 && x.comments.every((c) => c.state === "done");
export const moved = (x) => x.n > 0 && x.base && x.seen < x.now.seq;
export const level = (x) => !x ? "none" : x.comments.some((c) => c.state !== "done") ? "commented" : x.n === 0 ? "never" : x.n < 3 || moved(x) ? "looked" : "aligned";
export const LEVEL = { never: "Never looked at", looked: "Looked at", aligned: "Aligned", commented: "Commented", none: "Not drawn" };
export const flag = (x) => acted(x) ? "acted" : moved(x) ? "moved" : null;
export const FLAG = { acted: "Your comment was acted on", moved: "Changed since you looked" };
export const basis = (x) => [x.looks ? `looked at ${x.looks === 1 ? "once" : x.looks + " times"}` : null, x.comments.length ? plural(x.comments.length, "comment") : null].filter(Boolean).join(", ");
export const main = (step) => step.states[0] && shown(step.states[0])[0];
const all = (c) => c.steps.flatMap((s) => s.states.map((st) => shown(st)[0]));
export const alignedSteps = (c) => c.steps.filter((s) => level(main(s)) === "aligned").length;
export const group = (c) => all(c).some((x) => x && acted(x)) ? "acted" : all(c).some((x) => x && moved(x)) ? "moved" : c.steps.some((s) => level(main(s)) === "never") ? "never" : alignedSteps(c) === c.steps.filter(main).length ? "aligned" : "other";
export const GROUPS = [["acted", "Your comments, acted on"], ["moved", "Changed since you looked"], ["never", "Never looked at"], ["other", "Looked at"], ["aligned", "Aligned"]];
export const news = (p) => {
  const n = { acted: 0, moved: 0 };
  for (const c of p.cards) for (const x of all(c)) if (x) { if (acted(x)) n.acted++; else if (moved(x)) n.moved++; }
  return { ...n, texts: p.texts.length, awaited: !!p.awaited, any: !!(n.acted || n.moved || p.texts.length || p.awaited) };
};
export const newsWords = (p) => { const n = news(p); return [n.awaited && "An agent waits", n.acted && `${n.acted} acted on`, n.moved && `${n.moved} changed`, n.texts && plural(n.texts, "text")].filter(Boolean).join(" · ") || "Nothing new"; };
export const projects = () => P.map((p, i) => ({ p, i, n: news(p) })).sort((a, b) => b.n.awaited - a.n.awaited || b.n.any - a.n.any || (b.n.acted + b.n.moved) - (a.n.acted + a.n.moved));

// --- where the person is
export const here = () => {
  const p = P[S.p], card = p.cards[S.c], step = card?.steps[S.s], st = step?.states[S.x];
  return { p, card, step, st, pic: S.gone ?? (st && shown(st)[S.v]) };
};
// The list's order is kept until the page is opened again: looking never moves a card under the person.
export const grouped = () => {
  const p = P[S.p];
  S.order[S.p] ??= p.cards.map(group);
  const inBatch = (c) => !S.batch || c.steps.some((s) => s.states.some((st) => shown(st).some((x) => x.now.batch === p.awaited?.batch)));
  return GROUPS.map(([key, name]) => ({ key, name, cards: p.cards.map((c, i) => ({ c, i })).filter(({ c, i }) => S.order[S.p][i] === key && inBatch(c)) })).filter((g) => g.cards.length);
};
const first = (c) => { const card = P[S.p].cards[c]; for (const want of ["acted", "moved", "never"]) for (const [s, step] of card.steps.entries()) for (const [x, st] of step.states.entries()) { const k = shown(st)[0]; if (want === "never" ? level(k) === "never" && x === 0 : flag(k) === want) return { s, x }; } return { s: 0, x: 0 }; };
let render = () => {};
export const onRender = (f) => { render = f; };
export const draw = () => render();
const hist = new Map();
let timer = 0, showing = "";
export const go = (to) => {
  const card = to.c !== undefined && to.c !== S.c;
  if (card && to.s === undefined) Object.assign(to, first(to.c));
  Object.assign(S, { v: 0, gone: null, pen: null, menu: null, view: null }, to); arrive(); draw();
};
const arrive = () => {
  const { pic, p } = here(), key = pic && !S.gone ? `${pic.image}` : "";
  if (S.c >= 0) S.places[S.p] = { c: S.c, s: S.s, x: S.x };
  const url = new URLSearchParams({ variant: S.variant, project: p.name, card: p.cards[S.c]?.key ?? "", step: S.s, state: S.x, width: S.width, look: S.look });
  if (S.batch) url.set("batch", 1); if (S.open) url.set("open", 1);
  history.replaceState(null, "", "?" + url);
  if (S.gone) { S.base = S.cmp = null; return; }
  if (key === showing) return;
  showing = key; S.cmp = null; S.base = pic && pic.base && (pic.n === 0 || pic.seen < pic.now.seq) ? pic.base : null;
  watch();
};
// A look: the picture large, the window in front, 2 seconds. Once in 30 minutes.
const visible = () => S.variant !== "B" || S.open;
export const watch = () => {
  clearTimeout(timer); const { pic } = here();
  if (!pic || S.gone || !visible()) return;
  timer = setTimeout(() => {
    if (document.hidden || !document.hasFocus()) return watch();
    pic.seen = pic.now.seq;
    if (!S.counted.has(pic.image)) { S.counted.set(pic.image, true); pic.n++; pic.looks++; say(`Counted a look: ${LEVEL[level(pic)]}, ${basis(pic)}`); }
    document.querySelectorAll("[data-live]").forEach((el) => el.replaceWith(badge(pic)));
  }, 2000);
};
export const say = (t) => { const el = document.querySelector("#proto .said"); if (el) el.textContent = t; };
export const project = (i) => { if (i === S.p) { S.menu = null; return draw(); } S.p = i; S.batch = false; S.folds.clear(); const at = S.places[i] ?? { c: start() }; S.c = -1; go({ open: false, ...at }); };
export const start = () => grouped()[0]?.cards[0].i ?? 0;
export const flat = () => grouped().flatMap((g) => g.cards.map((x) => x.i));
export const turn = (by) => { const l = flat(), i = l.indexOf(S.c) + by; if (l[i] !== undefined) go({ c: l[i] }); };
export const stepBy = (by) => { const { card } = here(), s = S.s + by; if (card?.steps[s]) go({ s, x: 0 }); };
export const stateBy = (by) => { const { step } = here(), x = S.x + by; if (step?.states[x]) go({ x }); };
export const set = (k, v) => { S[k] = v; S.v = 0; S.order = {}; arrive(); draw(); };
export const review = (on) => { S.batch = on; S.c = -1; go({ c: start(), open: false }); };

// --- pictures
const scaleOf = (v) => v.scale > 1 ? v.scale : v.w >= 1100 && v.h > v.w * 1.3 && v.w < 1400 ? 3 : 1;   // phones stored before scales were
export const natural = (v) => v.w / scaleOf(v);
export const src = (v, css) => { const need = css * Math.min(devicePixelRatio, 2), w = [280, 560, 832, 1120].find((k) => k >= need && k < v.w); return w ? `/thumbnails/${v.sha}/${w}` : `/blobs/${v.sha}`; };
export const thumb = (x, height, max = 999) => { if (!x) return h("span", { class: "gap" }, "Not drawn"); const v = x.now, w = Math.min(max, Math.round(v.w / v.h * height)); return h("span", { class: "thumb", style: { width: Math.max(w, 26) + "px", height: height + "px" } }, h("img", { src: src(v, Math.max(w, 60)), loading: "lazy", alt: "" })); };
export const dot = (x) => h("i", { class: `dot ${x ? flag(x) ?? level(x) : "none"}`, title: x ? (FLAG[flag(x)] ?? LEVEL[level(x)]) : "Not drawn" });
export const badge = (x) => h("div", { class: "level " + level(x), "data-live": true }, h("b", {}, acted(x) ? "Look again" : LEVEL[level(x)]), basis(x) && h("span", {}, basis(x)), flag(x) && h("em", { class: flag(x) }, FLAG[flag(x)]));
const pct = (n, of_) => `${(n / of_) * 100}%`;
const mark = (g, v, n, cls = "") => h("span", { class: `mark ${g.width ? "" : "point"} ${cls}`, style: { left: pct(g.x, v.w), top: pct(g.y, v.h), ...(g.width ? { width: pct(g.width, v.w), height: pct(g.height, v.h) } : {}) } }, h("b", {}, n));
export const versus = () => S.cmp ?? S.base;
export const stage = (room) => {
  const { pic, step } = here();
  if (!pic) return h("p", { class: "gap big" }, `No test draws “${step?.name ?? ""}” yet.`);
  const b = versus(), two = S.two && b, w = Math.floor(Math.min(natural(pic.now), two ? (room - 24) / 2 : room));
  const one = (v, cap, live) => {
    const frame = h("span", { class: "frame" + (live ? " live" : ""), style: { width: w + "px" } }, h("img", { src: src(v, w), width: w, height: Math.round(w * v.h / v.w), alt: "" }));
    if (live) {
      if (b) frame.append(h("img", { class: "was", src: src(b, w), alt: "", style: { width: w + "px" } }));
      if (pic.outline && S.base && b === S.base && pic.outline.width * pic.outline.height < v.w * v.h / 2) frame.append(h("span", { class: "outline", style: { left: pct(pic.outline.x, v.w), top: pct(pic.outline.y, v.h), width: pct(pic.outline.width, v.w), height: pct(pic.outline.height, v.h) } }));
      (pic.comments ?? []).forEach((c, i) => c.seq === v.seq && frame.append(mark(c.geo, v, i + 1)));
      if (S.pen) frame.append(mark(S.pen, v, "+", "pen"));
      if (!S.gone) pencil(frame, v);
    }
    return h("figure", {}, h("figcaption", {}, cap), frame);
  };
  return h("div", { class: "stage" }, two && one(b, `v${b.seq}, ${ago(b.at)}${S.cmp ? "" : pic.looks ? ", the one you last looked at" : ", the one before"}`), one(pic.now, [`v${pic.now.seq}, ${ago(pic.now.at)}`, only(pic) && h("b", { class: "only" }, only(pic)), b && pic.said && b === S.base && h("span", { class: "amount" }, pic.said)], true));
};
const pencil = (frame, v) => {
  let from = null; const at = (e) => { const r = frame.getBoundingClientRect(); return [Math.max(0, Math.min(v.w, (e.clientX - r.left) / r.width * v.w)), Math.max(0, Math.min(v.h, (e.clientY - r.top) / r.height * v.h))]; };
  frame.addEventListener("pointerdown", (e) => { if (e.button) return; e.preventDefault(); from = at(e); });
  frame.addEventListener("pointerup", (e) => { if (!from) return; const [x, y] = at(e), [a, b] = from; from = null; const big = Math.abs(x - a) > v.w * 0.02 && Math.abs(y - b) > 8; S.pen = big ? { x: Math.min(a, x), y: Math.min(b, y), width: Math.abs(x - a), height: Math.abs(y - b) } : { x: a, y: b }; draw(); document.querySelector(".compose textarea")?.focus(); });
};
export const compose = () => {
  if (!S.pen) return null; const { pic } = here();
  const send = () => { const t = box.value.trim(); if (!t) return; pic.comments.push({ seq: pic.now.seq, geo: S.pen, text: t, state: "unread", note: "", at: Date.now() / 1000 }); S.pen = null; draw(); say("Commented: it becomes an issue. Press “AI 改好了” below to see what follows."); };
  const box = h("textarea", { rows: 3, placeholder: "What should change here?", onkeydown: (e) => { if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) send(); if (e.key === "Escape") { S.pen = null; draw(); } } });
  return h("div", { class: "compose" }, box, h("button", { class: "primary", onclick: send }, "Send ", h("kbd", {}, "⌘↵")), h("button", { onclick: () => { S.pen = null; draw(); } }, "Cancel"));
};
export const ago = (t) => { const m = (Date.now() / 1000 - t) / 60; return m < 60 ? `${Math.max(1, Math.round(m))} min ago` : m < 1440 ? `${Math.round(m / 60)} h ago` : `${Math.round(m / 1440)} d ago`; };

// --- what lies beside a picture
export const versions = (pic, then) => {
  if (hist.has(pic.image)) return hist.get(pic.image);
  hist.set(pic.image, null); fetch(`/history/${pic.image}`).then((r) => r.json()).then((v) => { hist.set(pic.image, v.filter((k) => k.seq <= pic.now.seq)); draw(); }); return null;
};
export const pickVersion = (v) => { const { pic } = here(); if (v.seq === pic.now.seq) return; S.cmp = versus()?.seq === v.seq && S.cmp ? null : v; draw(); };
export const versionList = () => {
  const { pic } = here(); if (!pic || S.gone || pic.now.seq < 2) return null; const l = versions(pic); if (!l || l.length < 2) return null;
  const on = versus()?.seq, row = (v) => h("li", {}, h("button", { class: v.seq === pic.now.seq ? "now" : v.seq === on ? "on" : "", onclick: () => pickVersion(v) }, h("span", { class: "vt" }, h("img", { src: src(v, 40), alt: "", loading: "lazy" })), h("span", {}, h("b", {}, `v${v.seq}`), v.seq === pic.now.seq ? " shown" : v.seq === on ? " compared with" : "", h("small", {}, ago(v.at)))));
  return [h("h3", {}, "Versions"), h("ul", { class: "versions" }, l.slice(0, 5).map(row)), l.length > 5 && h("details", {}, h("summary", {}, `${l.length - 5} older`), h("ul", { class: "versions" }, l.slice(5).map(row)))];
};
export const said = (pic) => pic?.comments?.length ? [h("h3", {}, "What you said"), h("ol", { class: "saidlist" }, pic.comments.map((c, i) => h("li", {}, h("p", { class: "you" }, h("b", { class: "tag" }, i + 1), c.text), h("p", { class: "quiet" }, `on v${c.seq}, ${ago(c.at)}`), c.state === "done" ? h("details", { class: "note", open: acted(pic) }, h("summary", {}, "Acted on"), h("p", {}, c.note)) : h("p", { class: "wait" }, "An agent is on it"))))] : null;
export const states = () => { const { step } = here(); return step?.states.length > 1 && !S.gone ? [h("h3", {}, "States ", h("kbd", {}, "↑"), h("kbd", {}, "↓")), h("ul", { class: "choices many" }, step.states.map((st, x) => h("li", {}, h("button", { class: x === S.x ? "on" : "", "data-near": x === S.x, onclick: () => go({ x }) }, dot(shown(st)[0]), st.state))))] : null; };
export const also = () => { const { st } = here(); const l = st && !S.gone ? shown(st) : []; return l.length > 1 ? [h("h3", {}, "Also drawn in"), h("ul", { class: "choices" }, l.map((x, v) => h("li", {}, h("button", { class: v === S.v ? "on" : "", onclick: () => go({ v }) }, dot(x), rest(x)))))] : null; };
export const holder = () => versus() && !S.gone ? h("button", { class: "hold", onpointerdown: () => hold(true) }, S.cmp ? `Hold to see v${S.cmp.seq}` : "Hold to see before", " ", h("kbd", {}, "H")) : null;
export const hold = (on) => document.body.classList.toggle("holding", on);

// --- the top's controls
export const seg = (k, opts) => h("span", { class: "seg", role: "group" }, opts.map(([v, t]) => h("button", { class: S[k] === v ? "on" : "", "aria-pressed": S[k] === v, onclick: () => set(k, v) }, t)));
export const switches = () => h("div", { class: "switches" }, seg("width", [["wide", "Wide"], ["narrow", "Narrow"]]), seg("look", [["light", "Light"], ["dark", "Dark"]]));
export const sideBySide = () => h("button", { class: S.two ? "on" : "", "aria-pressed": S.two, onclick: () => { S.two = !S.two; draw(); } }, "Side by side ", h("kbd", {}, "B"));
export const menu = (k) => { S.menu = S.menu === k ? null : k; draw(); document.querySelector(".pop input")?.focus(); };
export const switcherPop = () => {
  const rows = projects(); const list = h("ul", {}); let at = 0;
  const fill = (f = "") => { const l = rows.filter(({ p }) => p.name.toLowerCase().includes(f.toLowerCase())); at = Math.min(at, Math.max(0, l.length - 1));
    list.replaceChildren(...l.map(({ p, i, n }, k) => h("li", {}, h("button", { class: (i === S.p ? "here " : "") + (k === at ? "at" : ""), onclick: () => project(i) }, h("span", { class: "tick" }, i === S.p ? "✓" : ""), h("b", {}, p.name), h("span", { class: n.any ? "new" : "quiet" }, newsWords(p)))))); return l; };
  const find = h("input", { placeholder: "Find a project", "aria-label": "Find a project", oninput: () => { at = 0; fill(find.value); }, onkeydown: (e) => { const l = fill(find.value); if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); at = Math.max(0, Math.min(l.length - 1, at + (e.key === "ArrowDown" ? 1 : -1))); fill(find.value); } if (e.key === "Enter" && l[at]) project(l[at].i); if (e.key === "Escape") { S.menu = null; draw(); } } });
  fill(); return h("div", { class: "pop projects" }, find, list);
};
export const othersNew = () => P.some((p, i) => i !== S.p && news(p).any);
export const switcher = () => h("div", { class: "switcher" }, h("button", { class: "which", onclick: () => menu("projects"), "aria-expanded": S.menu === "projects" }, h("b", {}, P[S.p].name), " ▾", h("span", { class: "push" }), othersNew() && h("i", { class: "dot moved", title: "Another project has something new" }), h("kbd", {}, "G")), S.menu === "projects" && switcherPop());

// --- rows that are no card
const goneOf = new Map();
export const deletedRow = () => {
  const p = P[S.p], n = p.deleted.pictures ?? 0; if (!n || S.batch) return null; const l = goneOf.get(S.p);
  return h("details", { class: "fold", open: S.folds.has("gone"), ontoggle: (e) => { if (e.target.open === S.folds.has("gone")) return; e.target.open ? S.folds.add("gone") : S.folds.delete("gone"); if (e.target.open && !l) fetch(`/deleted/${p.id}`).then((r) => r.json()).then((v) => { goneOf.set(S.p, v); draw(); }); } }, h("summary", {}, "Deleted ", h("span", { class: "quiet" }, plural(n, "picture"))),
    l && h("ul", { class: "gones" }, l.slice(0, 60).map((x) => h("li", {}, h("button", { class: S.gone?.path === x.path ? "on" : "", onclick: () => { S.gone = { ...x, image: 0, comments: [], variant: "", n: 0, looks: 0 }; S.open = true; arrive(); draw(); } }, thumb(x, 32, 48), x.path.split("/").at(-1).replace(".png", ""))))));
};
export const awaitedRow = () => { const a = P[S.p].awaited; return a && !S.batch && h("button", { class: "awaited", onclick: () => review(true) }, h("b", {}, "An agent waits for you"), h("span", {}, a.why)); };
export const batchLine = () => { const a = P[S.p].awaited; return S.batch && a && h("div", { class: "batchline" }, h("div", {}, h("b", {}, "An agent waits: only what it asks about"), h("span", {}, a.why)), h("button", { onclick: () => review(false) }, "Whole project"), h("button", { class: "primary", onclick: () => { P[S.p].awaited = null; review(false); say("Submitted: the agent goes on with your comments."); } }, "Submit review")); };
export const textsRow = () => P[S.p].texts.length && !S.batch ? h("button", { class: "row textrow" + (S.view === "texts" ? " on" : ""), onclick: () => { S.view = "texts"; S.open = true; draw(); } }, h("span", { class: "count" }, P[S.p].texts.length), h("span", {}, h("b", {}, "Text to agree on"), h("small", {}, "What agents expect"))) : null;
export const texts = () => h("div", { class: "textitems" }, h("h1", {}, "Text to agree on"), P[S.p].texts.map((t, i) => h("article", {}, h("h2", {}, t.title), h("p", {}, t.body), ["Accept", "Ignore"].map((w) => h("button", { onclick: () => { P[S.p].texts.splice(i, 1); if (!P[S.p].texts.length) S.view = null; draw(); } }, w)))), !P[S.p].texts.length && h("p", { class: "quiet" }, "Nothing to agree on."));
export const clashRow = () => P[S.p].clashes && !S.batch ? h("details", { class: "fold" }, h("summary", {}, "Clashes ", h("span", { class: "quiet" }, P[S.p].clashes)), h("p", { class: "quiet" }, "Two pictures at one path: a fault of the render, for an agent to fix.")) : null;
