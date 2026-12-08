// A: the desk as settled. The project's list at the left under its switcher; the flow, then the picture.
import * as K from "./core.js"; const { h, S } = K;
export const name = "桌面：左边列表（谈定的样子）";
const row = ({ c, i }) => { const lead = c.steps.map(K.main).find((x) => x && K.flag(x)) ?? c.steps.map(K.main).find(Boolean); const n = c.steps.length;
  return h("li", {}, h("button", { class: "row" + (i === S.c && !S.gone && !S.view ? " on" : ""), "data-near": i === S.c && !S.gone, onclick: () => K.go({ c: i }) }, h("span", { class: "cover" }, lead && h("img", { src: K.src(lead.now, 64), alt: "", loading: "lazy" })), h("span", {}, h("b", {}, c.name), h("small", {}, `${K.plural(n, "step")}, ${K.alignedSteps(c)} aligned`), h("span", { class: "pips" }, c.steps.slice(0, 24).map((s) => K.dot(K.main(s))))))); };
const list = () => h("nav", { class: "list", "data-scroll": "list" }, K.switcher(), K.awaitedRow(), K.textsRow(),
  K.grouped().map((g) => g.key === "aligned" ? h("details", { class: "fold", open: S.folds.has("aligned") || g.cards.some((x) => x.i === S.c), ontoggle: (e) => e.target.open ? S.folds.add("aligned") : S.folds.delete("aligned") }, h("summary", {}, "Aligned ", h("span", { class: "quiet" }, g.cards.length)), h("ul", {}, g.cards.map(row))) : h("section", {}, h("h2", {}, h("i", { class: "dot " + (g.key === "other" ? "looked" : g.key) }), g.name, h("span", { class: "quiet" }, g.cards.length)), h("ul", {}, g.cards.map(row)))),
  K.deletedRow(), K.clashRow());
const strip = (card) => h("ol", { class: "strip", "data-scroll": "strip" + S.p + "-" + S.c }, card.steps.map((s, i) => h("li", {}, h("button", { class: i === S.s ? "on" : "", "data-near": i === S.s, onclick: () => K.go({ s: i, x: 0 }) }, K.thumb(K.main(s), 84, 150), h("span", { class: "cap" }, K.dot(K.main(s)), s.n && h("b", {}, s.n), " ", s.name)))));
export const page = () => {
  const { card, step, pic, st } = K.here();
  const top = h("header", { class: "top" }, h("div", { class: "title" }, h("h1", {}, S.gone ? "Deleted" : S.view === "texts" ? K.P[S.p].name : card?.name), !S.gone && !S.view && card?.desc && h("p", {}, card.desc)), K.sideBySide(), K.switches());
  const side = h("aside", { class: "side", "data-scroll": "side" }, S.gone ? [h("h2", {}, S.gone.path.split("/").at(-1)), h("p", { class: "quiet" }, "No test draws it any more. This is its last version.")] : [h("h2", {}, S.x ? st?.state : step?.name), pic && K.badge(pic), K.compose(), K.holder(), step?.desc && h("p", {}, step.desc), K.said(pic), K.states(), K.also(), K.versionList(), h("p", { class: "quiet path" }, "Click or drag on the picture to comment.")]);
  return h("div", { class: "deskA" }, list(), h("main", {}, K.batchLine(), top, S.view === "texts" ? K.texts() : [!S.gone && card && strip(card), h("div", { class: "work" }, side, h("div", { class: "room", "data-scroll": "room" + pic?.image }))]));
};
export const after = () => { const r = document.querySelector(".room"); if (r) r.append(K.stage(r.clientWidth - 48)); };
