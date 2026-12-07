// PROTOTYPE, variant B. One at a time: walk a flow picture by picture; its end asks for the one verdict.
import { S, h, here, goTo, moveCard, pass, send, notesOf, picture, counts, said, changed } from "./shared.js";
export const name = "One at a time";
let root, end = false, seen = new Set(), was = false, last = -1;
export const mount = (app) => { root = h("div", { class: "b" }); app.append(root); end = false; update(); };
// what is worth a look in a flow: each step, then under it only the states that visibly changed
const walk = (card) => card.steps.flatMap((s, i) => s.shots.map((x, j) => ({ i, j, x, main: !j && !s.gap })).filter((w) => w.main ? w.x.pics[0].outcome !== "same" : w.x.pics[0].outcome === "changed"));
const list = () => { const { card } = here(), w = walk(card); return w.length ? w : card.steps.flatMap((s, i) => s.shots.map((x, j) => ({ i, j, x, main: !j }))); };
const index = (l) => Math.max(0, l.findIndex((w) => w.i === S.at[1] && w.j === S.at[2]));
const step = (d) => { const l = list(), k = index(l); if (end) { if (d < 0) { end = false; changed(); } return; } const n = l[k + d]; if (n) return goTo(S.at[0], n.i, n.j); if (d > 0) { end = true; changed(); } else if (S.at[0]) moveCard(-1); };
const on = (card) => { end = false; pass(card, true); };
export const update = () => {
  if (last !== S.at[0]) { end = false; last = S.at[0]; }
  const { card } = here(), l = list(), k = index(l), w = l[k], p = w?.x.pics[0], s = w && card.steps[w.i]; if (p) seen.add(p); was = false;
  const skipped = card.steps.flatMap((q) => q.shots).length - l.length, mine = notesOf(card).length;
  const roomH = innerHeight - 250, roomW = innerWidth - 590;
  const fit = (v) => Math.min(roomH, roomW * Math.min(v.h / v.w, 2.4));
  const top = h("nav", { class: "top" }, S.projects.map((q) => h("button", { class: q === card.project ? "on" : "", style: `--n:${Math.max(4, q.cards.length)};--d:${100 * q.cards.filter((c) => S.passed.has(c.i)).length / q.cards.length}%`, onclick: () => goTo((q.cards.find((c) => !S.passed.has(c.i)) ?? q.cards[0]).i) }, `${q.name} ${q.cards.filter((c) => !S.passed.has(c.i)).length}`)));
  const flip = p && h("div", { class: "flip" }, picture(p, { height: fit(p.now), draw: true }), p.before && h("div", { class: "under" }, picture(p, { side: "before", height: fit(p.now), diff: false })));
  const mid = end || !p ? h("div", { class: "mid" }, h("div", { class: "end" }, h("div", {}, h("p", { class: "quiet" }, card.project.name), h("h1", {}, `That was “${card.name}”`), h("p", { class: "quiet", style: "margin-top:8px" }, mine ? `You commented on ${mine}. Passing keeps those open.` : "Nothing to change?")),
      h("div", { class: "sheet" }, l.slice(0, 24).map((q) => picture(q.x.pics[0], { height: l.length > 12 ? 130 : 210, tag: "button", onclick: () => { end = false; goTo(card.i, q.i, q.j); } }))),
      h("div", { class: "acts" }, h("button", { class: "btn", onclick: () => step(-1) }, "Back"), S.notes.length > 0 && h("button", { class: "btn send", onclick: send }, `Send ${S.notes.length} comment${S.notes.length > 1 ? "s" : ""}`), h("button", { class: "btn go", onclick: () => on(card) }, mine ? "Pass the rest, next flow" : "Pass, next flow", h("kbd", {}, "P")))))
    : h("div", { class: "mid" },
      h("div", { class: "say" }, h("p", { class: "quiet" }, card.name), h("h1", {}, w.main ? s.name : w.x.state), h("p", {}, w.main ? s.desc : `Another state of “${s.name}”`), h("p", { class: "o o-" + p.outcome }, said(p)), h("p", { class: "quiet" }, `${k + 1} of ${l.length} in this flow`)),
      h("div", { class: "show" }, flip),
      h("div", { class: "do" }, h("button", { class: "btn big", onclick: () => step(1) }, "Next", h("kbd", {}, "Space")),
        p.before && h("button", { class: "btn", onpointerdown: () => peek(true), onpointerup: () => peek(false), onpointerleave: () => peek(false) }, "Hold: before", h("kbd", {}, "B")),
        h("button", { class: "btn", onclick: () => on(card) }, "Pass whole flow", h("kbd", {}, "P")),
        h("p", { class: "quiet" }, "Drag on the picture to comment."), skipped > 0 && h("p", { class: "quiet" }, `Not in this walk, but passed with the flow: ${skipped} more states, new or with no visible change.`),
        S.notes.length > 0 && h("button", { class: "btn send", onclick: send }, `Send ${S.notes.length} comment${S.notes.length > 1 ? "s" : ""}`)));
  const film = h("div", { class: "film" }, (end ? [] : l).map((q, i) => h("button", { class: `${!end && i === k ? "on" : ""} ${seen.has(q.x.pics[0]) ? "seen" : ""}`, ariaLabel: q.x.state, onclick: () => { end = false; goTo(card.i, q.i, q.j); } }, picture(q.x.pics[0], { height: q.main ? 76 : 50 }))));
  root.replaceChildren(top, mid, film); film.querySelector(".on")?.scrollIntoView({ inline: "center", block: "nearest" });
};
const peek = (v) => root.querySelector(".flip")?.classList.toggle("was", v);
addEventListener("keyup", (e) => { if (e.key === "b" && root?.isConnected) peek(false); });
export const keys = (k) => { const f = { " ": () => step(1), ArrowRight: () => step(1), ArrowLeft: () => step(-1), p: () => on(here().card), b: () => peek(true), ArrowDown: () => moveCard(1), ArrowUp: () => moveCard(-1) }[k]; f?.(); return !!f; };
