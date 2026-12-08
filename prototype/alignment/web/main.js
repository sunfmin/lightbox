import { P, S, h, draw, onRender, go, start, turn, stepBy, stateBy, hold, menu, watch, say, here } from "./core.js";
import * as A from "./a.js"; import * as B from "./b.js"; import * as C from "./c.js";
const V = { A, B, C }, app = document.getElementById("app"), keys = Object.keys(V); if (!V[S.variant]) S.variant = "A";
const flip = (by) => { S.variant = keys[(keys.indexOf(S.variant) + by + 3) % 3]; S.menu = null; S.open = false; go({}); watch(); };
document.getElementById("proto").append(
  h("button", { onclick: () => flip(-1), title: "[" }, "‹"), h("b", { class: "vname" }), h("button", { onclick: () => flip(1), title: "]" }, "›"),
  h("button", { title: "同一张图半小时内只算一次；按这里让时间过去，并重新排列表", onclick: () => { S.counted.clear(); S.order = {}; draw(); watch(); say("过了半小时：再停 2 秒会再算一次，列表已重排"); } }, "过半小时"),
  h("button", { title: "假装你提的意见都改好了", onclick: () => { let n = 0; for (const p of P) for (const c of p.cards) for (const s of c.steps) for (const t of s.states) for (const x of t.pics) for (const m of x.comments) if (m.state !== "done") { m.state = "done"; m.note = "(prototype) Done as you asked."; x.n = 0; n++; } S.order = {}; draw(); say(n ? `改好了 ${n} 条，画面排到列表最前` : "先在图上点一下，提条意见"); } }, "AI 改好了"),
  h("span", { class: "said" }, "原型：看过的次数是示例，图和意见是真的"));
onRender(() => {
  const keep = [...document.querySelectorAll("[data-scroll]")].map((e) => [e.dataset.scroll, e.scrollTop, e.scrollLeft]);
  app.className = "v" + S.variant; app.replaceChildren(V[S.variant].page()); V[S.variant].after?.();
  for (const [k, t, l] of keep) { const e = document.querySelector(`[data-scroll="${k}"]`); if (e) { e.scrollTop = t; e.scrollLeft = l; } }
  document.querySelectorAll("[data-near]").forEach((e) => e.scrollIntoView({ block: "nearest", inline: "nearest" }));
  document.querySelector(".vname").textContent = `${S.variant}  ${V[S.variant].name}`;
});
addEventListener("keydown", (e) => {
  if (e.metaKey || e.ctrlKey || e.altKey || e.target.closest?.("input, textarea")) return;
  const k = { ArrowLeft: () => stepBy(-1), ArrowRight: () => stepBy(1), ArrowUp: () => stateBy(-1), ArrowDown: () => stateBy(1), j: () => turn(1), k: () => turn(-1), g: () => menu("projects"), b: () => { S.two = !S.two; draw(); }, h: () => hold(true), "[": () => flip(-1), "]": () => flip(1),
    Escape: () => { if (S.menu || S.pen) { S.menu = S.pen = null; } else { S.open = false; S.gone = null; S.view = null; } draw(); }, Enter: () => { if (S.variant === "B" && !S.open && e.target === document.body) { S.open = true; draw(); watch(); } } }[e.key.length === 1 ? e.key.toLowerCase() : e.key];
  if (k) { if (e.key !== "Enter") e.preventDefault(); k(); }
});
addEventListener("keyup", (e) => e.key.toLowerCase() === "h" && hold(false)); for (const k of ["pointerup", "blur"]) addEventListener(k, () => hold(false));
addEventListener("pointerdown", (e) => { if (S.menu && !e.target.closest(".pop, .which, .crumb")) { S.menu = null; draw(); } });
addEventListener("resize", () => draw());
const want = new URLSearchParams(location.search).get("card"), at = P[S.p].cards.findIndex((c) => c.key === want), m = S.menu, o = S.view;
go(at >= 0 ? { c: at, s: S.s, x: S.x } : { c: start() }); if (m || o) { S.menu = m; S.view = o; draw(); }
