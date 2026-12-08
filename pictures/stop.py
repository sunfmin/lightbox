# /// script
# requires-python = ">=3.12"
# ///
"""`qa/up.sh`'s server, stopped: tests that it ends, and leaves nothing but the
fixture it keeps.

    uv run pictures/stop.py

It starts `pictures/serve.py` as `qa/up.sh` does, its temporary directory and
its kept fixtures in a place of the test's, and, once its pages answer, sends
SIGTERM to `uv` and to the Python under it, as `pkill -f` does: `uv` passes its
own on, so Python is told twice. Both, and the `lightbox` they started, must
end within ten seconds, the temporary store and binary removed, and one whole
fixture kept. It prints one JSON object and exits 1 when they do not. Like
pictures.py it is not in `./gate.sh`: the store is drawn in a browser.
"""

import json
import os
import signal
import socket
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path


def under(pid: int) -> list[int]:
    """The processes `pid` started, and theirs."""
    found = subprocess.run(["pgrep", "-P", str(pid)], capture_output=True, text=True).stdout.split()
    return [one for child in map(int, found) for one in (child, *under(child))]


def alive(pid: int) -> bool:
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    return True


class Up:
    """`serve.py` started on a free port, its temporary directory `at/tmp` and
    its kept fixtures `at/kept`; killed on leaving, if it did not end."""

    def __init__(self, at: Path, *args: str, script: str = "pictures/serve.py", **env: str) -> None:
        with socket.socket() as free:
            free.bind(("127.0.0.1", 0))
            port = free.getsockname()[1]
        self.url = f"http://127.0.0.1:{port}"
        self.tmp, self.kept = at / "tmp", at / "kept"
        self.tmp.mkdir(exist_ok=True)
        self.log = tempfile.TemporaryFile("w+")
        self.started = []
        self.server = subprocess.Popen(["uv", "run", "--quiet", script, str(port), "--kept", str(self.kept), *args],
                                       env=dict(os.environ, TMPDIR=str(self.tmp), **env), stdout=subprocess.DEVNULL, stderr=self.log)

    def __enter__(self):
        return self

    def __exit__(self, *_) -> None:
        for pid in (*self.started, *under(self.server.pid), self.server.pid):
            if alive(pid):
                os.kill(pid, signal.SIGKILL)
        self.server.wait()
        self.log.close()

    def said(self) -> str:
        """What it wrote on stderr so far."""
        self.log.seek(0)
        return self.log.read()

    def answered(self) -> None:
        """Returns once its pages answer; ends the test when they do not."""
        deadline = time.monotonic() + 300
        while True:
            try:
                urllib.request.urlopen(self.url).close()
                break
            except OSError:
                if self.server.poll() is not None or time.monotonic() > deadline:
                    sys.exit(f"{Path(sys.argv[0]).stem}: the server did not come up: {self.said()}")
                time.sleep(0.1)
        self.started = under(self.server.pid)

    def stop(self) -> list[int]:
        """Stops it, and answers the processes alive ten seconds later."""
        for pid in (self.server.pid, self.started[0]):
            os.kill(pid, signal.SIGTERM)
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline and (self.server.poll() is None or any(map(alive, self.started))):
            time.sleep(0.1)
        return [pid for pid in self.started if alive(pid)]


def main() -> None:
    with tempfile.TemporaryDirectory() as scratch, Up(Path(scratch)) as up:
        up.answered()
        left = up.stop()
        stores = list(up.tmp.glob("lightbox-qa-*"))
        # The fixture, and the lock beside it.
        kept = sorted(path.suffix for path in up.kept.iterdir())
    print(json.dumps({"stopped": not left, "processes_left": len(left), "stores_left": len(stores), "kept": kept}))
    sys.exit(1 if left or stores or kept != ["", ".lock"] else 0)


if __name__ == "__main__":
    main()
