# /// script
# requires-python = ">=3.12"
# ///
"""PROTOTYPE, throwaway, never to merge. The desk as the owner settled it on
2026-12-08: one project with a switcher, width and appearance chosen at the top,
no Pass, an alignment worked out from looks and comments, a picture's versions
and comments beside it, the deleted in the list, a batch looked at in place.
Three layouts of it, ?variant=A|B|C, over the running lightbox's own pictures
and comments. It only reads; HOW OFTEN A PICTURE WAS LOOKED AT IS MADE UP, and
so are the review an agent waits on and the text items (nothing records or has them yet).

    uv run prototype/alignment/server.py    # http://127.0.0.1:20290/?variant=A
"""
import hashlib, json, sys, urllib.error, urllib.request
from functools import cache
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

LIVE, PORT, HERE = "http://127.0.0.1:20295", 20290, Path(__file__).parent

def raw(path):
    with urllib.request.urlopen(LIVE + path, timeout=30) as r: return r.read(), r.headers.get("content-type")
def get(path): return json.loads(raw("/api" + path)[0])
def h(x): return int(hashlib.sha256(str(x).encode()).hexdigest()[:8], 16)

def ver(v): return v and {"seq": v["seq"], "sha": v["sha256"], "w": v["width"], "h": v["height"], "scale": v.get("scale") or 1, "at": v["created_at"], "batch": v["batch"]}

def pic(p, mood):
    """A picture with MADE-UP looks, after its card's mood."""
    seen = p["version"]["seq"]
    visible = bool(p.get("baseline")) and p.get("said") != "No visible change"
    n = {"aligned": 3 + h(p["image"]) % 6, "changed": 3 + h(p["image"]) % 4, "never": 0, "some": h(p["image"]) % 3}[mood]
    if mood == "changed" and visible and h(p["path"]) % 3 == 0: seen = p["baseline"]["seq"]
    return {"image": p["image"], "path": p["path"], "variant": p.get("variant") or "", "now": ver(p["version"]), "base": ver(p.get("baseline")) if visible else None,
            "said": p.get("said"), "outline": p.get("outline"), "n": n, "looks": n, "seen": seen if n else 0, "comments": []}

@cache
def data():
    """Read once: restart to see what came since."""
    out, d = [], get("/")
    for k, (row, p) in enumerate(zip(d["inbox"], d["desk"])):
        cards = []
        for i, c in enumerate(p["cards"]):
            mood = ["changed", "aligned", "never", "some", "aligned", "never"][(i + k) % 6]
            cards.append({"key": c["key"], "kind": c["kind"], "name": c["name"], "desc": c.get("description") or "", "steps": [
                {"n": s.get("number"), "name": s["name"], "desc": s.get("description") or "", "states": [
                    {"state": st["state"], "pics": [pic(x, mood) for x in st["pictures"]], "folded": len(st.get("folded") or [])} for st in s["states"]]} for s in c["steps"]]})
        out.append({"id": p["project"], "name": p["name"], "cards": cards, "clashes": row["clashes"], "deleted": p.get("deleted") or {}, "texts": [], "awaited": None})
    # The comments are real, with the agents' notes; each was acted on.
    pics = {x["image"]: x for p in out for c in p["cards"] for s in c["steps"] for st in s["states"] for x in st["pics"]}
    for r in range(1, 60):
        try: view = get(f"/reviews/{r}")
        except urllib.error.HTTPError: continue
        for im in view.get("images", []):
            x = pics.get(im.get("image"))
            if not x: continue
            for c in im["comments"]:
                x["comments"].append({"seq": im.get("version") if isinstance(im.get("version"), int) else (im.get("version") or {}).get("seq"), "geo": c["geometry"], "text": c["text"], "state": c["state"], "note": c.get("note") or "", "at": view.get("submitted_at")})
                x["n"], x["looks"] = 0, max(x["looks"], 2)
    for p in out:
        if p["name"] == "chessmirror":
            batches = [x["now"]["batch"] for c in p["cards"] for s in c["steps"] for st in s["states"] for x in st["pics"]]
            p["awaited"] = {"batch": max(set(batches), key=batches.count), "who": "An agent", "why": "Is this layout right before I go on to the other boards?"}
        if p["name"] == "lightbox":
            p["texts"] = [{"title": "The export says how many pictures it holds", "body": "The last line of `lightbox db export` counts the pictures written."},
                          {"title": "A comment keeps its place when the picture grows", "body": "A mark on version 3 is at the same spot on version 4."}]
    return out

def history(image): return [ver(v["version"]) for v in get(f"/images/{image}")["versions"]]

def deleted(project):
    found = {}
    def walk(o):
        if isinstance(o, dict):
            if "image" in o and isinstance(o.get("version"), dict): found.setdefault(o["image"], {"path": o["path"], "now": ver(o["version"])})
            for v in o.values(): walk(v)
        elif isinstance(o, list):
            for v in o: walk(v)
    walk(get(f"/projects/{project}/deleted"))
    return list(found.values())

class Server(ThreadingHTTPServer): request_queue_size = 256   # a wall asks for many pictures at once

class Handler(SimpleHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def __init__(self, *a): super().__init__(*a, directory=str(HERE / "web"))
    def log_message(self, *a): pass
    def end_headers(self):
        if not getattr(self, "kept", False): self.send_header("cache-control", "no-store")
        super().end_headers()
    def send(self, body, kind, keep=False):
        self.kept = keep
        self.send_response(200); self.send_header("content-type", kind); self.send_header("content-length", str(len(body)))
        if keep: self.send_header("cache-control", "max-age=86400")
        self.end_headers(); self.kept = False; self.wfile.write(body)
    def do_GET(self):
        part = self.path.split("?")[0].strip("/").split("/")
        js = lambda x: self.send(json.dumps(x).encode(), "application/json")
        if part[0] == "data.json": return js(data())
        if part[0] == "history": return js(history(int(part[1])))
        if part[0] == "deleted": return js(deleted(int(part[1])))
        if part[0] in ("blobs", "thumbnails"):
            body, kind = raw(self.path); return self.send(body, kind, True)
        return super().do_GET()

if __name__ == "__main__":
    print(f"http://127.0.0.1:{PORT}/?variant=A  {len(data())} projects", flush=True); Server(("127.0.0.1", PORT), Handler).serve_forever()
