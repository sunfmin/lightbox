# /// script
# requires-python = ">=3.12"
# dependencies = ["pillow==11.3.0"]
# ///
"""PROTOTYPE, throwaway. Three redesigns of lightbox's inbox, from the projects
to a picture's comparison, switchable via ?variant=A|B|C, over the running
lightbox's own data. It only reads: no verdict or comment leaves the browser.

    uv run prototype/redesign/diffs.py     # once: how much each change changes
    uv run prototype/redesign/server.py    # http://127.0.0.1:20290
"""
import functools, io, json, re, urllib.request
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from PIL import Image

LIVE, PORT, HERE = "http://127.0.0.1:20295", 20290, Path(__file__).parent
CACHE = HERE / ".cache"
CACHE.mkdir(exist_ok=True)
DIFFS = json.loads((CACHE / "diffs.json").read_text()) if (CACHE / "diffs.json").exists() else {}

def get(path): return urllib.request.urlopen(LIVE + path).read()

def pic(v):
    ver, base = v["version"], v.get("baseline")
    changed = v["outcome"] == "changed" and base
    d = DIFFS.get(f"{base['sha256']}:{ver['sha256']}") if changed else None
    small = lambda x: {"sha": x["sha256"], "w": x["width"], "h": x["height"], "seq": x["seq"]}
    out = v["outcome"]
    if d and d["share"] == 0: out = "same"     # changed bytes, nothing an eye can find
    return {"image": v["image"], "path": v["path"], "outcome": out, "now": small(ver), "at": ver["created_at"],
            "before": small(base) if changed else None, "diff": d, "variant": v.get("variant") or {}}

def state(s, **more):
    folded = set(s.get("folded", []))
    r = s["representative"]
    order = [r] + [i for i in range(len(s["variants"])) if i != r and i not in folded]
    return {"state": s["state"], "pics": [pic(s["variants"][i]) for i in order], **more}

def card(c):
    if c["card"] == "flow":
        f = c["flow"]
        steps = [{"n": i + 1, "name": s["name"], "desc": s.get("description") or "", "gap": s["picture"] == "gap",
                  "shots": ([state(s["rendered"])] if s.get("rendered") else []) + [state(o) for o in s.get("others", [])]}
                 for i, s in enumerate(f["steps"])]
        return {"kind": "flow", "name": f["name"], "desc": f.get("description") or "", "steps": steps}
    if c["card"] == "screen":
        s = c["screen"]
        return {"kind": "screen", "name": s["screen"], "desc": "", "steps":
                [{"n": None, "name": x["state"], "desc": "", "gap": False, "shots": [state(x)]} for x in s["states"]]}
    d = c["directory"]
    return {"kind": "folder", "name": d["directory"].split("/")[-1], "desc": d["directory"], "steps":
            [{"n": None, "name": Path(i["path"]).stem, "desc": "", "gap": False, "shots": [{"state": Path(i["path"]).stem, "pics": [pic(i)]}]} for i in d["images"]]}

@functools.cache   # read once: restart to see what came since
def data():
    out = []
    for p in json.loads(get("/api/"))["inbox"]:
        page = json.loads(get(p["page"].replace("/projects", "/api/projects", 1)))
        out.append({"id": p["id"], "name": p["project"].split("/")[-1], "since": p["since"], "clashes": p["clashes"],
                    "cards": [card(c) for c in page["cards"]]})
    return out

class Server(ThreadingHTTPServer): request_queue_size = 256   # a wall asks for many pictures at once

class Handler(SimpleHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def __init__(self, *a): super().__init__(*a, directory=str(HERE / "web"))
    def log_message(self, *a): pass
    def send(self, body, kind, keep):
        self.send_response(200); self.send_header("content-type", kind); self.send_header("content-length", str(len(body)))
        self.send_header("cache-control", "max-age=86400" if keep else "no-store"); self.end_headers(); self.wfile.write(body)
    def do_GET(self):
        if self.path == "/data.json": return self.send(json.dumps(data()).encode(), "application/json", False)
        if m := re.fullmatch(r"/pic/([0-9a-f]{64})/(\d{2,4})", self.path):
            file = CACHE / f"{m[1]}-{m[2]}.webp"
            if not file.exists():
                im = Image.open(io.BytesIO(get("/blobs/" + m[1]))).convert("RGB")
                w = min(int(m[2]), im.width); b = io.BytesIO()
                im.resize((w, max(1, round(im.height * w / im.width))), Image.LANCZOS, reducing_gap=2).save(b, "WEBP", quality=86)
                file.write_bytes(b.getvalue())
            return self.send(file.read_bytes(), "image/webp", True)
        return super().do_GET()

if __name__ == "__main__":
    print(f"http://127.0.0.1:{PORT}/?variant=A", flush=True)
    Server(("127.0.0.1", PORT), Handler).serve_forever()
