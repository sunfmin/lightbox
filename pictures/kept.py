# /// script
# requires-python = ">=3.12"
# ///
"""`qa/up.sh`'s servers, beside each other and one after another: tests that the
fixture is drawn once for what it is made from, and that each has its own.

    uv run pictures/kept.py

It starts `pictures/serve.py` as `qa/up.sh` does, its kept fixtures in a place
of the test's, and checks:

- two started at once with none kept both answer, one of them having drawn the
  fixture;
- a third answers with no browser to draw in;
- a review submitted to the first is in neither the second nor the third: each
  files its own, the same review and issue number, and names only its own files;
- the kept fixture is as it was, to the byte;
- a changed binary draws another, and so does a changed drawing script;
- of many kept, the least lately used are cleared, those in use are not.

It prints one JSON object and exits 1 on the first check that fails. Like
pictures.py it is not in `./gate.sh`: the store is drawn in a browser.
"""

import fcntl
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from stop import Up

BINARY = Path("target/debug/lightbox")


def check(holds: bool, what: str) -> None:
    if not holds:
        sys.exit(f"kept: not so: {what}")


def drew(up: Up) -> int:
    return up.said().count("serve: drawing the fixture")


def lightbox(up: Up, *args: str, stdin: str = "") -> dict:
    """The answer of a `lightbox` command run on the server `up`."""
    done = subprocess.run([str(BINARY), *args, "--server", up.url], input=stdin, capture_output=True, text=True)
    check(done.returncode == 0, f"lightbox {args} answers: {done.stdout}{done.stderr}")
    return json.loads(done.stdout)


def submit(up: Up, summary: str) -> dict:
    return lightbox(up, "submit", "-", stdin=json.dumps({
        "kind": "lightbox.review", "version": 1, "batch": None, "summary": summary,
        "images": [{"image": 1, "version": 1, "verdict": "needs_change", "comments": []}]}))


def contents(at: Path) -> dict:
    """Each file under `at`, and what it holds."""
    return {str(path.relative_to(at)): hashlib.sha256(path.read_bytes()).hexdigest()
            for path in at.rglob("*") if path.is_file()}


def main() -> None:
    with tempfile.TemporaryDirectory() as scratch:
        at = Path(scratch).resolve()
        with Up(at) as first, Up(at) as second:
            first.answered()
            second.answered()
            check(drew(first) + drew(second) == 1, "two at once draw one fixture")
            before = contents(first.kept)
            check(len(before) > 2, "the fixture is kept")
            sent = submit(first, "Said to the first")
            check(sent["delivery"]["state"] == "delivered", f"the first files an issue: {sent}")
            with Up(at, PLAYWRIGHT_BROWSERS_PATH=str(at / "no-browser")) as third:
                third.answered()
                check(drew(third) == 0, "a third draws nothing")
                stores = set()
                for name, up in (("second", second), ("third", third)):
                    check(submit(up, f"Said to the {name}") == sent, f"the {name} files as if alone")
                for name, up in (("first", first), ("second", second), ("third", third)):
                    feedback = lightbox(up, "feedback")
                    said = [one["summary"] for one in feedback["summaries"] if one["summary"].startswith("Said to")]
                    check(said == [f"Said to the {name}"], f"the {name} has its own review alone: {said}")
                    files = [Path(one["file"]) for one in feedback["feedback"]]
                    check(files and all(file.is_file() and file.is_relative_to(up.tmp) for file in files),
                          f"the {name} names files of a copy: {files}")
                    stores |= {file.relative_to(up.tmp).parts[0] for file in files}
                check(len(stores) == 3, f"each has a store of its own: {stores}")
                for up in (first, second, third):
                    check(not up.stop(), "each stops")
        check(contents(at / "kept") == before, "the kept fixture is as it was")

        # More bytes at its end: another binary, that runs the same.
        changed = at / "lightbox"
        shutil.copy(BINARY, changed)
        with open(changed, "ab") as file:
            file.write(b"changed")
        scripts = at / "pictures"
        shutil.copytree("pictures", scripts, ignore=shutil.ignore_patterns("out", "__pycache__"))
        with open(scripts / "pictures.py", "a") as file:
            file.write("# changed\n")
        for what, args, script in (("binary", changed, "pictures/serve.py"), ("drawing script", BINARY, str(scripts / "serve.py"))):
            with Up(at, "--binary", str(args), script=script) as up:
                up.answered()
                check(drew(up) == 1, f"a changed {what} draws the fixture anew")
                up.stop()

        # Twenty older ones, the oldest of them a start's now.
        for n in range(20):
            (at / f"kept/old-{n}").mkdir()
            (at / f"kept/old-{n}.lock").touch()
            os.utime(at / f"kept/old-{n}.lock", (n, n))
        with open(at / "kept/old-0.lock") as lock, Up(at, "--binary", str(BINARY)) as up:
            fcntl.flock(lock, fcntl.LOCK_EX)
            up.answered()
            check(drew(up) == 0, "the first fixture is still kept")
            up.stop()
        kept = {path.name for path in (at / "kept").iterdir() if not path.suffix}
        old = {name for name in kept if name.startswith("old-")}
        check(old == {"old-0", *(f"old-{n}" for n in range(15, 20))} and len(kept) == 9,
              f"the eight last used and the one in use stay: {sorted(kept)}")
    print(json.dumps({"kept": "as it should be"}))


if __name__ == "__main__":
    main()
