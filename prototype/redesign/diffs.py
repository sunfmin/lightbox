# /// script
# requires-python = ">=3.12"
# dependencies = ["pillow==11.3.0", "numpy==2.3.3"]
# ///
"""PROTOTYPE. How much each `changed` picture really differs from its baseline:
read from the running lightbox, written to .cache/diffs.json."""
import io, json, sys, urllib.request
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import numpy as np
from PIL import Image
LIVE = "http://127.0.0.1:20295"
CACHE = Path(__file__).parent / ".cache"

def get(path): return urllib.request.urlopen(LIVE + path).read()
def walk(o):
    if isinstance(o, dict):
        if "image" in o and "version" in o and isinstance(o["version"], dict): yield o
        for v in o.values(): yield from walk(v)
    elif isinstance(o, list):
        for v in o: yield from walk(v)

def diff(pair):
    a, b = (Image.open(io.BytesIO(get("/blobs/" + s))).convert("RGB") for s in pair)
    if a.size != b.size: return pair, {"resized": True, "share": 1, "box": [0, 0, 1, 1]}
    d = np.abs(np.asarray(a, np.int16) - np.asarray(b, np.int16)).max(axis=2)
    any_, seen = int((d > 0).sum()), d > 24          # `seen`: a difference an eye can find
    n = int(seen.sum()); h, w = d.shape; box = None
    if n:
        ys, xs = np.where(seen.any(1))[0], np.where(seen.any(0))[0]
        box = [xs[0] / w, ys[0] / h, (xs[-1] + 1) / w, (ys[-1] + 1) / h]
        box = [round(float(v), 4) for v in box]
    return pair, {"any": any_, "seen": n, "share": n / (w * h), "box": box}

if __name__ == "__main__":
    pairs, shown = set(), {}
    for p in json.loads(get("/api/"))["inbox"]:
        page = json.loads(get(f"/api/projects/{p['id']}/inbox"))
        for i in walk(page["cards"]):
            if i.get("outcome") == "changed" and i.get("baseline"):
                pairs.add((i["baseline"]["sha256"], i["version"]["sha256"]))
    print(len(pairs), "pairs", flush=True)
    with ProcessPoolExecutor(8) as ex: out = {f"{a}:{b}": d for (a, b), d in ex.map(diff, sorted(pairs), chunksize=4)}
    CACHE.mkdir(exist_ok=True); (CACHE / "diffs.json").write_text(json.dumps(out))
    v = list(out.values())
    print("resized", sum("resized" in d for d in v), "| no visible pixel", sum(d["share"] == 0 for d in v),
          "| <0.01%", sum(0 < d["share"] < 1e-4 for d in v), "| <1%", sum(1e-4 <= d["share"] < .01 for d in v), "| >=1%", sum(d["share"] >= .01 for d in v))
