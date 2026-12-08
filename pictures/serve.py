# /// script
# requires-python = ">=3.12"
# dependencies = ["playwright==1.65.3"]
# ///
"""lightbox served on the fixture store `pictures.py` pictures, for a browser to
walk its pages: `qa/up.sh <port>` runs it, for `trot-cli replay`.

    uv run pictures/serve.py <port> [--binary <path>] [--kept ~/.cache/lightbox-qa]

Each server has a temporary directory of its own, removed once it is stopped:
a copy of the binary, and a copy of the fixture. So several run at once, and
what is done in one is seen in no other. Without `--binary` it builds this
tree's.

The fixture is drawn in a browser once and kept under `--kept`, named by what
it was made from, the binary and the scripts here: another of either draws
another. The last `KEPT` used stay.

Since the ledger project's review went undelivered, the stand-in tracker has
come to list its checkout: delivered again, it becomes an issue. Each batch
names its worktree under `/fixtures`, not the directory it was drawn in, so the
pages read the same each run. `kept.py` and `stop.py` test it.
"""

import argparse
import contextlib
import fcntl
import hashlib
import json
import os
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile
from pathlib import Path

from pictures import Fixture, environment

HERE = Path(__file__).resolve().parent

# How many fixtures stay, the last used first, at some 4 MB each: worktrees
# beside each other have each their own binary.
KEPT = 8


def stop(*_) -> None:
    """Ends the run through each `finally`, once: `uv` passes on a stop Python
    may have had itself, and a second one would break off the first's end,
    the server left running and waited for."""
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
    sys.exit(0)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("port", type=int)
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--kept", type=Path, default=Path.home() / ".cache" / "lightbox-qa")
    args = parser.parse_args()
    signal.signal(signal.SIGTERM, stop)
    scratch = Path(tempfile.mkdtemp(prefix="lightbox-qa-")).resolve()
    try:
        binary, fixture = scratch / "lightbox", scratch / "fixture"
        if args.binary:
            shutil.copy(args.binary, binary)
        else:
            build(binary)
        copy_fixture(args.kept.resolve(), binary, fixture)
        subprocess.run([str(binary), "serve", "--listen", f"127.0.0.1:{args.port}"], env=environment(fixture), check=True)
    finally:
        shutil.rmtree(scratch, ignore_errors=True)


def build(to: Path) -> None:
    """This tree's `lightbox`, built and copied to `to`. `cargo build` puts a
    new file in place with nothing to build, and `serve` ends once the file it
    runs from is another, so no server runs from cargo's; and one start at a
    time builds and copies, so none copies a file being written."""
    tree = HERE.parent
    with open(__file__) as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        subprocess.run(["cargo", "build", "--quiet", "-p", "lightbox", "--features", "local,serve,remote"],
                       cwd=tree, check=True)
        shutil.copy(tree / "target/debug/lightbox", to)


def copy_fixture(root: Path, binary: Path, to: Path) -> None:
    """The fixture `binary` fills, copied to `to` from the one kept under
    `root`, drawn first where none is. It is drawn beside its place and moved
    there whole, its lock held: a start beside this one waits, then copies."""
    root.mkdir(parents=True, exist_ok=True)
    kept = root / made_from(binary)
    with held(lock_of(kept)):
        os.utime(lock_of(kept))
        if not kept.is_dir():
            print(f"serve: drawing the fixture, to keep it at {kept}", file=sys.stderr, flush=True)
            part = part_of(kept)
            shutil.rmtree(part, ignore_errors=True)
            part.mkdir()
            try:
                draw(part, binary)
                part.rename(kept)
            finally:
                shutil.rmtree(part, ignore_errors=True)
        shutil.copytree(kept, to)
    checkouts = [{"name": name, "path": str(to / name), "base": "main"} for name in ("harbor", "ledger")]
    (to / "checkouts.json").write_text(json.dumps(checkouts))
    clear(root)


def made_from(binary: Path) -> str:
    """A name for what a fixture is made from: `binary`, and each script of
    this directory this run has loaded, whichever they are."""
    loaded = {Path(module.__file__).resolve() for module in list(sys.modules.values()) if getattr(module, "__file__", None)}
    whole = hashlib.sha256()
    for path in (binary, *sorted(path for path in loaded if path.parent == HERE)):
        with open(path, "rb") as file:
            whole.update(hashlib.file_digest(file, "sha256").digest())
    return whole.hexdigest()[:16]


def draw(at: Path, binary: Path) -> None:
    """The fixture, drawn and filled by `binary` in the empty directory `at`."""
    from playwright.sync_api import sync_playwright

    with sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        fixture = Fixture(at, binary, browser)
        fixture.build()
        browser.close()
    store = sqlite3.connect(fixture.env["LIGHTBOX_DB"])
    store.execute("UPDATE batches SET worktree = replace(worktree, ?, '/fixtures')", (str(at),))
    store.commit()
    store.close()


def lock_of(kept: Path) -> Path:
    return kept.with_name(f"{kept.name}.lock")


def part_of(kept: Path) -> Path:
    return kept.with_name(f"{kept.name}.part")


@contextlib.contextmanager
def held(path: Path, how: int = fcntl.LOCK_EX):
    """The lock file at `path` held, which the system lets go however this
    process ends. `clear` removes lock files: one removed while this waited
    for it guards nothing, so the one there now is taken instead."""
    while True:
        with open(path, "w") as lock:
            fcntl.flock(lock, how)
            try:
                there = os.path.samestat(os.fstat(lock.fileno()), path.stat())
            except FileNotFoundError:
                there = False
            if there:
                yield
                return


def clear(root: Path) -> None:
    """Every fixture under `root` removed but the `KEPT` last used and those
    a start has now, and what a killed start left of one with it."""

    def used(lock: Path) -> float:
        try:
            return lock.stat().st_mtime
        except FileNotFoundError:  # Cleared by a start beside this one.
            return 0

    for lock in sorted(root.glob("*.lock"), key=used, reverse=True)[KEPT:]:
        with contextlib.suppress(BlockingIOError), held(lock, fcntl.LOCK_EX | fcntl.LOCK_NB):
            kept = lock.with_suffix("")
            shutil.rmtree(kept, ignore_errors=True)
            shutil.rmtree(part_of(kept), ignore_errors=True)
            lock.unlink()


if __name__ == "__main__":
    main()
