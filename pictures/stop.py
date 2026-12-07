# /// script
# requires-python = ">=3.12"
# ///
"""`qa/up.sh`'s server, stopped: tests that it ends, and leaves nothing.

    uv run pictures/stop.py

It starts `pictures/serve.py` as `qa/up.sh` does and, once its pages answer,
sends SIGTERM to `uv` and to the Python under it, as `pkill -f` does: `uv`
passes its own on, so Python is told twice. Both, and the `lightbox` they
started, must end within ten seconds, the temporary store removed. It prints
one JSON object and exits 1 when they do not. Like pictures.py it is not in
`./gate.sh`: the store is drawn in a browser.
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


def main() -> None:
    with socket.socket() as free:
        free.bind(("127.0.0.1", 0))
        port = free.getsockname()[1]
    with tempfile.TemporaryDirectory() as scratch:
        server = subprocess.Popen(["uv", "run", "--quiet", "pictures/serve.py", str(port)], env=dict(os.environ, TMPDIR=scratch))
        started = []
        try:
            deadline = time.monotonic() + 300
            while True:
                try:
                    urllib.request.urlopen(f"http://127.0.0.1:{port}/").close()
                    break
                except OSError:
                    if server.poll() is not None or time.monotonic() > deadline:
                        sys.exit("stop: the server did not come up")
                    time.sleep(0.2)
            started = under(server.pid)
            for pid in (server.pid, started[0]):
                os.kill(pid, signal.SIGTERM)
            deadline = time.monotonic() + 10
            while time.monotonic() < deadline and (server.poll() is None or any(map(alive, started))):
                time.sleep(0.1)
            left = [pid for pid in started if alive(pid)]
            stores = [path.name for path in Path(scratch).glob("lightbox-qa-*")]
        finally:
            for pid in (*started, server.pid):
                if alive(pid):
                    os.kill(pid, signal.SIGKILL)
            server.wait()
    print(json.dumps({"stopped": not left, "processes_left": len(left), "stores_left": len(stores)}))
    sys.exit(1 if left or stores else 0)


if __name__ == "__main__":
    main()
