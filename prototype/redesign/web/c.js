// PROTOTYPE, variant C. A wall: every flow of every project on one surface; look by zooming and opening in place.
import { S, h, goTo, here, moveStep, pass, send, notesOf, picture, crop, counts, said, changed, ago } from "./shared.js";
export const name = "Wall";
let root, lanes, tray, size = 190, open = null, fanned = new Set();
export const mount = (app) => {
  lanes = new Map(); tray = h("div"); open = null;
  const slider = h("input", { type: "range", min: 90, max: 420, value: size, ariaLabel: "Picture size", oninput: () => { size = +slider.value; S.cards.forEach(paint); } });
  root = h("div", { class: "c" }, h("header", { class: "bar" }, h("b", {}, "lightbox"), h("nav", {}, S.projects.map((p) => h("button", { onclick: () => root.querySelector(`#p${p.id}`).scrollIntoView() }, p.name))), h("label", {}, "Size", slider)),
    S.projects.map((p) => [h("h2", { id: "p" + p.id }, p.name, h("small", {}, `${p.cards.length} flows and screens, waiting ${ago(p.since)}`)), p.cards.map((c) => { const e = h("section"); lanes.set(c, e); return e; })]), tray);
  app.append(root); S.cards.forEach(paint); foot();
  if (S.at[0]) lanes.get(here().card).scrollIntoView(); else scrollTo(0, 0);
};
const show = (card, i, j) => { const same = open && open.card === card && S.at[1] === i && S.at[2] === j, old = open?.card; open = same ? null : { card }; if (old && old !== card) paint(old); goTo(card.i, i, j); };
const paint = (card) => {
  const e = lanes.get(card), keep = e.querySelector(".run")?.scrollLeft ?? 0;
  if (S.passed.has(card.i)) { e.className = "done"; e.replaceChildren(h("span", {}, `✓ ${card.name}`), h("button", { onclick: () => { S.passed.delete(card.i); changed(); } }, "Undo")); return; }
  e.className = "lane"; const isOpen = open?.card === card;
  const shot = (x, i, j, hh) => { const p = x.pics[0]; return picture(p, { height: hh, tag: "button", class: `${p.outcome === "same" || p.outcome === "unchanged" ? "dim" : ""} ${isOpen && S.at[1] === i && S.at[2] === j ? "on" : ""}`, ariaLabel: x.state, onclick: () => show(card, i, j) }); };
  const steps = card.steps.map((s, i) => { const main = s.gap ? null : s.shots[0], rest = s.shots.slice(main ? 1 : 0), id = card.i + "." + i, fan = fanned.has(id), first = main?.pics[0];
    const w = first ? size / Math.min(2.4, first.now.h / first.now.w) : size / 2;
    return h("div", { class: "st" }, h("div", { class: "deck" }, main ? shot(main, i, 0, size) : h("div", { class: "gap", style: `height:${size}px;width:${size / 2}px` }, "Not drawn"),
      rest.length > 0 && h("button", { class: "more", title: `${rest.length} other states`, onclick: () => { fan ? fanned.delete(id) : fanned.add(id); paint(card); } }, fan ? "‹" : `+${rest.length}`),
      fan && h("div", { class: "fan" }, rest.map((x, j) => { const b = shot(x, i, j + (main ? 1 : 0), size - 34); return h("div", { style: `width:${b.style.width}` }, b, h("div", { class: "cap" }, x.state)); }))),
      h("div", { class: "cap", style: `width:${Math.max(w, 84)}px` }, s.n ? `${s.n} ` : "", s.name), first && first.outcome !== "new" && h("div", { class: "o o-" + first.outcome }, said(first))); });
  const kids = [h("div", { class: "lab" }, h("h3", {}, card.name), h("p", {}, card.desc), h("p", { class: "quiet" }, counts(card)), h("button", { class: "btn", onclick: () => { if (isOpen) open = null; pass(card); } }, notesOf(card).length ? "Pass the rest" : "Pass")), h("div", { class: "run" }, steps)];
  if (isOpen) { const { step, shot: x, pic: p } = here(); if (p) {
    const room = innerHeight - 190 - (S.notes.length ? 116 : 0), two = p.before && p.outcome !== "same", zoom = two && p.diff?.box && !p.diff.resized && p.diff.share < .35 && p.now.h > p.now.w;
    const wide = innerWidth - 48 - 248 - (zoom ? 388 : 0), fit = (v) => Math.min(room, (two ? (wide - 28) / 2 : wide) * Math.min(2.4, v.h / v.w));
    kids.push(h("div", { class: "open" }, h("div", { class: "txt" }, h("h3", {}, S.at[2] ? x.state : step.name), h("p", { class: "o-" + p.outcome }, said(p)), h("p", {}, step.desc), h("p", { class: "quiet", style: "margin-top:12px" }, "Drag on the picture to comment. ← → for the next step.")),
      two && h("figure", {}, h("figcaption", {}, "Before"), picture(p, { side: "before", height: fit(p.before) })), h("figure", {}, h("figcaption", {}, "Now"), picture(p, { height: fit(p.now), draw: true })),
      zoom && h("div", {}, h("figure", {}, h("figcaption", {}, "What changed, before"), crop(p, p.diff.box, 360, 240, "before")), h("figure", { style: "margin-top:16px" }, h("figcaption", {}, "What changed, now"), crop(p, p.diff.box, 360, 240))),
      h("button", { class: "x", onclick: () => { open = null; paint(card); } }, "Close", h("kbd", {}, "Esc")))); } }
  e.replaceChildren(...kids); e.querySelector(".run").scrollLeft = keep;
};
const foot = () => { tray.className = S.notes.length ? "tray" : ""; tray.replaceChildren(...(S.notes.length ? [h("b", {}, `${S.notes.length} not sent`), h("ol", {}, S.notes.map((n, i) => h("li", {}, h("button", { onclick: () => { const x = n.pic.shot, c = x.card; const old = open?.card; open = { card: c }; if (old) paint(old); goTo(c.i, c.steps.indexOf(x.step), x.step.shots.indexOf(x)); lanes.get(c).scrollIntoView(); } }, crop(n.pic, n.box, 72, 48), h("span", {}, h("b", {}, `${i + 1} `), n.text))))), h("button", { class: "btn send", onclick: send }, "Send to the agents")] : [])); };
let lastPassed = new Set();
export const update = () => { const c = here().card; paint(c); S.cards.forEach((x) => { if (S.passed.has(x.i) !== lastPassed.has(x.i) && x !== c) paint(x); }); lastPassed = new Set(S.passed); foot(); if (open) lanes.get(c).querySelector(".open")?.scrollIntoView({ block: "start" }); };
export const keys = (k) => { if (!open) return false; if (k === "Escape") { const c = open.card; open = null; paint(c); return true; } if (k === "ArrowRight") return moveStep(1), true; if (k === "ArrowLeft") return moveStep(-1), true; return false; };
