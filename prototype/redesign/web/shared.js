// PROTOTYPE. What the three variants share: the data, what the person did (in
// memory only), where they are, and a picture one can draw on. No layout.
export const S = { projects: [], cards: [], at: [0, 0, 0, 0], passed: new Set(), notes: [], before: true };
const subs = []; export const on = (f) => subs.push(f); export const changed = () => subs.forEach((f) => f());
export const h = (tag, props = {}, ...kids) => {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) if (v != null) k === "class" ? (e.className = v) : k === "style" ? (e.style.cssText = v) : k === "data" ? Object.assign(e.dataset, v) : (e[k] = v);
  e.append(...kids.flat(9).filter((k) => k != null && k !== false)); return e;
};
export const load = async (at) => {
  S.projects = await (await fetch("data.json")).json();
  S.projects.forEach((p) => p.cards.forEach((c) => { c.project = p; c.i = S.cards.push(c) - 1;
    c.steps.forEach((s) => s.shots.forEach((x) => { x.step = s; x.card = c; x.pics.forEach((q) => (q.shot = x)); })); }));
  const want = (at || "").split(".").map(Number);
  if (want.length === 4 && S.cards[want[0]]?.steps[want[1]]) S.at = want;
};
// where the person is: card, step, state under the step, variant of the state
export const here = () => { const [c, s, x, v] = S.at, card = S.cards[c], step = card.steps[s], shot = step.shots[x]; return { card, step, shot, pic: shot?.pics[v] }; };
export const goTo = (c, s = 0, x = 0, v = 0) => { S.at = [c, s, x, v]; changed(); };
export const moveStep = (d) => { const [c, s] = S.at, n = S.cards[c].steps.length; if (s + d < 0 || s + d >= n) return false; goTo(c, s + d); return true; };
export const moveShot = (d) => { const [c, s, x] = S.at, n = S.cards[c].steps[s].shots.length; if (x + d >= 0 && x + d < n) goTo(c, s, x + d); };
export const moveCard = (d) => { let c = S.at[0] + d; while (S.cards[c] && S.passed.has(c)) c += d; if (S.cards[c]) goTo(c); return !!S.cards[c]; };
export const notesOf = (card) => S.notes.filter((n) => n.pic.shot.card === card);
export const pass = (card, next) => { S.passed.add(card.i); if (!next || !moveCard(1)) changed(); toast(`Passed “${card.name}”${notesOf(card).length ? ", except what you commented on" : ""}`, "Undo", () => { S.passed.delete(card.i); goTo(card.i); }); };
export const send = () => { const n = S.notes.length; S.notes = []; changed(); toast(`Prototype: ${n} comment${n > 1 ? "s" : ""} would go to the agents as issues`); };
export const toast = (text, act, f) => { document.querySelector(".toast")?.remove(); const t = h("div", { class: "toast", role: "status" }, text, act && h("button", { onclick: () => { t.remove(); f(); } }, act)); document.body.append(t); setTimeout(() => t.remove(), 6000); };
// words
export const said = (p) => p.outcome === "new" ? "New" : p.outcome === "same" ? "No visible change" : p.outcome === "unchanged" ? "Unchanged"
  : p.diff?.resized ? "Changed size" : p.diff ? `${p.diff.share < .001 ? "<0.1" : (p.diff.share * 100).toFixed(p.diff.share < .1 ? 1 : 0)}% changed` : "Changed";
export const tally = (card) => { const t = { new: 0, changed: 0, same: 0, unchanged: 0 }; card.steps.forEach((s) => s.shots.forEach((x) => t[x.pics[0].outcome]++)); return t; };
export const counts = (card) => { const t = tally(card); return [t.changed && `${t.changed} changed`, t.new && `${t.new} new`, t.same && `${t.same} no visible change`].filter(Boolean).join(", "); };
// the step that tells a card apart: the one whose picture changed most, else the last
export const cover = (card) => { let best = null, w = -1; card.steps.forEach((s) => { const p = s.shots[0]?.pics[0]; if (!p || s.gap) return; const k = p.outcome === "changed" ? 1 + (p.diff?.share ?? 0) : p.outcome === "new" ? .5 + s.n / 100 : 0; if (k > w) (w = k), (best = p); }); return best ?? card.steps.flatMap((s) => s.shots)[0]?.pics[0]; };
export const variantName = (p, first) => Object.entries(p.variant).filter(([k, v]) => p === first ? ["appearance", "language"].includes(k) : first.variant[k] !== v).map(([, v]) => v).join(" ") || Object.values(p.variant)[0] || "same";
export const ago = (t) => { const x = (Date.now() / 1000 - t) / 3600; return x < 24 ? `${Math.round(x)} h` : `${Math.round(x / 24)} d`; };
// a picture: `height` or `width` in px; the side "now" carries the change's box and the comments
export const picture = (p, { height, width, side = "now", diff = true, draw = false, tag = "div", tall = 2.4, ...more }) => {
  const v = p[side], ratio = Math.min(v.h / v.w, tall), cut = v.h / v.w / ratio; // `cut`: how much longer the whole is than shown
  const w = Math.round(width ?? height / ratio), hh = Math.round(w * ratio), px = [160, 320, 640, 1280, 2560].find((n) => n >= w * Math.min(devicePixelRatio, 2)) ?? 2560;
  const e = h(tag, { ...more, class: `pic ${more.class ?? ""} ${draw ? "draw" : ""}`, style: `width:${w}px;height:${hh}px` }, h("img", { loading: "lazy", src: `pic/${v.sha}/${px}`, alt: "", draggable: false }));
  const put = (b, cls, label) => e.append(h("div", { class: "box " + cls, style: `left:${b[0] * 100}%;top:${b[1] * cut * 100}%;width:${(b[2] - b[0]) * 100}%;height:${(b[3] - b[1]) * cut * 100}%` }, label && h("b", {}, label)));
  if (diff && p.outcome === "changed" && p.diff?.box && !p.diff.resized && p.diff.share < .35) put(p.diff.box, "diff");
  if (side === "now") S.notes.forEach((n, i) => n.pic === p && put(n.box, "note", i + 1));
  if (draw) e.onpointerdown = (d) => {
    if (d.button) return; d.preventDefault(); document.querySelector(".composer")?.remove(); e.querySelector(".fresh")?.remove(); e.setPointerCapture(d.pointerId);
    const r = e.getBoundingClientRect(), at = (m) => [Math.min(1, Math.max(0, (m.clientX - r.left) / r.width)), Math.min(1, Math.max(0, (m.clientY - r.top) / r.height))];
    const a = at(d); let b = a; const mark = h("div", { class: "box note fresh" }); e.append(mark);
    const show = () => { mark.style.cssText = `left:${Math.min(a[0], b[0]) * 100}%;top:${Math.min(a[1], b[1]) * 100}%;width:${Math.abs(a[0] - b[0]) * 100}%;height:${Math.abs(a[1] - b[1]) * 100}%`; };
    e.onpointermove = (m) => { b = at(m); show(); };
    e.onpointerup = (m) => {
      e.onpointermove = e.onpointerup = null; b = at(m);
      if (Math.abs(a[0] - b[0]) * r.width < 6) { a[0] = Math.max(0, a[0] - .04); b = [Math.min(1, a[0] + .08), Math.min(1, a[1] + .03)]; } show();
      const box = [Math.min(a[0], b[0]), Math.min(a[1], b[1]) / cut, Math.max(a[0], b[0]), Math.max(a[1], b[1]) / cut];
      const text = h("textarea", { placeholder: "What should change here?" }), close = () => { c.remove(); mark.remove(); };
      const save = () => { if (!text.value.trim()) return close(); S.notes.push({ pic: p, box, text: text.value.trim() }); close(); changed(); };
      const m2 = mark.getBoundingClientRect(), c = h("div", { class: "composer", style: `left:${Math.min(innerWidth - 316, m2.right + 10)}px;top:${Math.min(innerHeight - 200, Math.max(8, m2.top))}px` }, text, h("div", {}, h("button", { class: "btn", onclick: close }, "Cancel"), h("button", { class: "btn send", onclick: save }, "Comment")));
      text.onkeydown = (k) => { if (k.key === "Escape") close(); if (k.key === "Enter" && !k.shiftKey && !k.isComposing) { k.preventDefault(); save(); } };
      document.body.append(c); text.focus();
    };
  };
  return e;
};
// a piece of a picture around `box`, as wide and high as asked
export const crop = (p, box, w, hh, side = "now") => {
  const v = p[side], bw = Math.max(.12, (box[2] - box[0]) * 1.3), bh = Math.max(.02, (box[3] - box[1]) * 1.3), scale = Math.min(w / bw, hh / (bh * v.h / v.w), 1400), cx = (box[0] + box[2]) / 2, cy = (box[1] + box[3]) / 2;
  const iw = Math.max(w, scale), ih = iw * v.h / v.w, clamp = (x, lo) => Math.min(0, Math.max(lo, x));
  return h("div", { class: "crop", style: `width:${w}px;height:${hh}px` }, h("img", { loading: "lazy", alt: "", src: `pic/${v.sha}/1280`, style: `width:${iw}px;left:${clamp(w / 2 - cx * iw, w - iw)}px;top:${clamp(hh / 2 - cy * ih, hh - ih)}px` }));
};
