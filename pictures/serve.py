# /// script
# requires-python = ">=3.12"
# dependencies = ["playwright==1.65.3"]
# ///
"""lightbox served on the fixture store `pictures.py` pictures, for a browser to
walk its pages: `qa/up.sh <port>` runs it, for `trot-cli replay`.

    uv run pictures/serve.py <port> [--binary target/debug/lightbox]

The store is made anew in a temporary directory, removed once the server is
stopped. Since the ledger project's review went undelivered, the stand-in
tracker has come to list its checkout: delivered again, it becomes an issue.
Each batch names its worktree under `/fixtures`, not the temporary directory,
so the pages read the same each run.
"""

import argparse
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile
from pathlib import Path

from playwright.sync_api import sync_playwright

from pictures import Fixture


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("port", type=int)
    parser.add_argument("--binary", default="target/debug/lightbox")
    args = parser.parse_args()
    # A stop, whichever signal, ends the run through `finally`.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
    scratch = Path(tempfile.mkdtemp(prefix="lightbox-qa-")).resolve()
    try:
        with sync_playwright() as playwright:
            browser = playwright.chromium.launch()
            fixture = Fixture(scratch, Path(args.binary).resolve(), browser)
            fixture.build()
            browser.close()
        fixture.tracker([{"name": name, "path": str(scratch / name), "base": "main"} for name in ("harbor", "ledger")])
        store = sqlite3.connect(fixture.env["LIGHTBOX_DB"])
        store.execute("UPDATE batches SET worktree = replace(worktree, ?, '/fixtures')", (str(scratch),))
        store.commit()
        store.close()
        subprocess.run([str(fixture.binary), "serve", "--listen", f"127.0.0.1:{args.port}"], env=fixture.env, check=True)
    finally:
        shutil.rmtree(scratch, ignore_errors=True)


if __name__ == "__main__":
    main()
