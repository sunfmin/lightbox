// PROTOTYPE. Loads the data once, mounts the variant ?variant= names, and the switcher.
import { S, load, h, on } from "./shared.js";
import * as A from "./a.js"; import * as B from "./b.js"; import * as C from "./c.js";
const all = { A, B, C }, names = Object.keys(all), app = document.getElementById("app");
const url = new URLSearchParams(location.search);
let now = names.includes(url.get("variant")) ? url.get("variant") : "A";
const bar = h("div", { id: "switch" });
const paint = () => bar.replaceChildren(
  h("button", { onclick: () => go(-1), ariaLabel: "Previous variant" }, "←"),
  h("span", {}, `${now} (${all[now].name})`, h("small", {}, `${S.passed.size} passed, ${S.notes.length} comments · shift + ← →`)),
  h("button", { onclick: () => go(1), ariaLabel: "Next variant" }, "→"));
const mount = () => { document.body.className = "v" + now; app.replaceChildren(); all[now].mount(app); paint(); };
const go = (d) => { now = names[(names.indexOf(now) + d + names.length) % names.length]; url.set("variant", now); url.set("at", S.at.join(".")); history.replaceState(0, "", "?" + url); mount(); };
on(() => { url.set("at", S.at.join(".")); url.set("variant", now); history.replaceState(0, "", "?" + url); all[now].update(); paint(); });
addEventListener("keydown", (e) => {
  if (/TEXTAREA|INPUT/.test(e.target.tagName) || e.metaKey || e.ctrlKey || e.altKey) return;
  if (e.shiftKey && e.key === "ArrowLeft") return go(-1);
  if (e.shiftKey && e.key === "ArrowRight") return go(1);
  if (all[now].keys(e.key)) e.preventDefault();
});
await load(url.get("at"));
document.body.append(bar); mount();
