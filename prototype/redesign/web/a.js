// PROTOTYPE, variant A. A desk: the list, the flow, the picture, in one window.
import { S, h, here, goTo, moveStep, moveShot, moveCard, pass, send, notesOf, picture, crop, cover, counts, said, variantName, changed } from "./shared.js";
export const name = "Desk";
let root, rail, main, notes;
export const mount = (app) => { rail = h("nav", { class: "rail" }); main = h("main", { class: "main" }); notes = h("aside"); root = h("div", { class: "a" }, rail, main, notes); app.append(root); rows(); update(); rail.querySelector(".on")?.scrollIntoView({ block: "center" }); };
const rows = () => rail.replaceChildren(h("h1", {}, "Waiting for you", h("span", { class: "quiet left" })),
  ...S.projects.flatMap((p) => [h("h2", {}, p.name, h("span", {}, p.cards.length)), ...p.cards.map((c) => { const q = cover(c);
    return h("button", { class: "row", data: { i: c.i }, onclick: () => goTo(c.i) }, q ? (q.diff?.box && !q.diff.resized ? crop(q, q.diff.box, 36, 36) : picture(q, { width: 36, diff: false, tall: 1 })) : h("i"), h("span", {}, c.name, h("small", {}, counts(c))), h("em")); })]));
export const update = () => {
  const { card, step, shot, pic } = here();
  rail.querySelector(".left").textContent = `${S.cards.length - S.passed.size} left`;
  rail.querySelectorAll(".row").forEach((r) => { const i = +r.dataset.i, n = notesOf(S.cards[i]).length; r.classList.toggle("on", i === card.i); r.classList.toggle("done", S.passed.has(i)); r.lastChild.textContent = S.passed.has(i) ? "✓" : n || ""; });
  rail.querySelector(".on")?.scrollIntoView({ block: "nearest" });
  const side = !!S.notes.length, room = innerHeight - 290, wide = innerWidth - 272 - 200 - (side ? 280 : 0) - 48;
  const two = pic?.before && S.before && pic.outcome !== "same", fit = (v) => Math.max(260, Math.min(room, ((two ? (wide - 28) / 2 : wide) * Math.min(v.h / v.w, 2.4))));
  const keep = main.querySelector(".steps")?.scrollLeft ?? 0;
  main.replaceChildren(
    h("header", { class: "head" }, h("div", {}, h("h1", {}, card.name), h("p", { class: "quiet" }, card.desc || counts(card))),
      h("button", { class: "btn", onclick: () => { S.before = !S.before; changed(); } }, S.before ? "Hide before" : "Show before", h("kbd", {}, "B")),
      S.passed.has(card.i) ? h("button", { class: "btn", onclick: () => { S.passed.delete(card.i); changed(); } }, "Undo pass")
        : h("button", { class: "btn go", onclick: () => pass(card, true) }, notesOf(card).length ? "Pass the rest" : "Pass this flow", h("kbd", {}, "P"))),
    h("div", { class: "steps" }, card.steps.map((s, i) => { const p = s.gap ? null : s.shots[0]?.pics[0];
      return h("button", { class: s === step ? "on" : "", onclick: () => goTo(card.i, i) }, p ? picture(p, { height: 112 }) : h("div", { class: "gap" }, "Not drawn"),
        h("span", { class: "cap", style: p ? `max-width:${Math.max(72, 112 * p.now.w / p.now.h)}px` : "max-width:72px" }, s.n ? `${s.n} ` : "", s.name)); })),
    h("section", { class: "stage" },
      h("div", { class: "side" }, h("h2", {}, step.name), pic && h("p", { class: "o o-" + pic.outcome }, said(pic)), h("p", {}, step.desc),
        step.shots.length > 1 && h("div", { class: "states" }, step.shots.map((x, i) => h("button", { class: x === shot ? "on" : "", onclick: () => goTo(card.i, S.at[1], i) }, x.state, h("i", { class: "o-" + x.pics[0].outcome })))),
        shot?.pics.length > 1 && h("div", { class: "states" }, h("p", { class: "quiet" }, "Also drawn in"), shot.pics.map((q, i) => h("button", { class: q === pic ? "on" : "", onclick: () => goTo(card.i, S.at[1], S.at[2], i) }, variantName(q, shot.pics[0]))))),
      h("div", { class: "view" }, pic ? [two && h("figure", {}, h("figcaption", {}, "Before"), picture(pic, { height: fit(pic.before), side: "before" })),
        h("figure", {}, h("figcaption", {}, two ? "Now. Drag on it to comment" : "Drag on it to comment"), picture(pic, { height: fit(pic.now), draw: true }))] : h("p", {}, "No test draws this step yet."))));
  main.querySelector(".steps").scrollLeft = keep; main.querySelector(".steps .on")?.scrollIntoView({ inline: "nearest", block: "nearest" });
  notes.className = side ? "notes" : "";
  notes.replaceChildren(...(side ? [h("h2", {}, `${S.notes.length} not sent`), h("ol", {}, S.notes.map((n, i) => { const x = n.pic.shot, c = x.card;
    return h("li", {}, h("button", { onclick: () => goTo(c.i, c.steps.indexOf(x.step), x.step.shots.indexOf(x), x.pics.indexOf(n.pic)) }, crop(n.pic, n.box, 248, 96), h("p", { style: "margin-top:6px" }, h("b", {}, `${i + 1} `), n.text), h("p", { class: "quiet" }, `${c.project.name}, ${c.name}`)), h("button", { class: "quiet", onclick: () => { S.notes.splice(i, 1); changed(); } }, "Remove")); })),
    h("div", { class: "foot" }, h("button", { class: "btn send", onclick: send }, "Send to the agents"))] : []));
};
export const keys = (k) => { const f = { ArrowRight: () => moveStep(1), ArrowLeft: () => moveStep(-1), ArrowDown: () => moveShot(1), ArrowUp: () => moveShot(-1), j: () => moveCard(1), k: () => moveCard(-1), p: () => pass(here().card, true), b: () => { S.before = !S.before; changed(); } }[k]; f?.(); return !!f; };
