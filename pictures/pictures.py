# /// script
# requires-python = ">=3.12"
# dependencies = ["playwright==1.65.3"]
# ///
"""lightbox's own page pictures: the desk and its receipt, in every fixture case,
pictured in a headless browser at a narrow and a wide window, light and dark.

    uv run pictures/pictures.py [--binary target/debug/lightbox] [--out pictures/out]

It builds a fixture store with a built `lightbox` (`cargo build -p lightbox
--features local,serve,remote` first): projects of an invented app, batches
with manifests and flows, a clash, a folder batch, a review delivered and one
undelivered, comments and a note. It serves the store, pictures each case, and
writes the pictures with their manifest (`lightbox add --help`) under `--out`,
then hands them to the `lightbox` on the PATH, the person's own store, as one
batch (`keep`): without one there, or when it refuses, one line on stderr says
so and the run ends as it would. Run it on a committed worktree: the person's
inbox holds only batches whose commit landed (`lightbox inbox --help`), so
with changes not committed it keeps nothing and says so. The person's way through the pages is
`lightbox.flows.json` at the repo's root. Every time in the store
is fixed and every fixture picture drawn from fixed HTML, so a run of unchanged
pages writes nearly the same bytes: a few edge pixels of a page may differ.
One run at a time: a second waits for the first, and says so on stderr.

Playwright's Chromium is the one `uvx playwright@1.65.3 install chromium`
installs. The run is not in `./gate.sh`: a browser is too slow for the fast
gate, and the pages' views are tested through `/api` there.
"""

import argparse
import contextlib
import fcntl
import json
import os
import shutil
import sqlite3
import subprocess
import sys
import time
import urllib.parse
import urllib.request
from pathlib import Path

# Every time in the fixture store: 2026-11-02 09:00 UTC, then a minute on per
# row, so the pages read the same each run.
EPOCH = 1793610000

# The reader's clock as each page is pictured: a day past the first batch.
NOW = EPOCH + 86400

# The pixels an invented app screen is drawn at to a point, an iPhone's;
# its manifest says so, and the pages draw it at its points.
PHONE_SCALE = 3

# The windows each page is pictured at, by the `width` variant's value.
WIDTHS = {"narrow": 390, "wide": 1440}
APPEARANCES = ("light", "dark")

HARBOR = "https://example.test/fixtures/harbor"
LEDGER = "https://example.test/fixtures/ledger"
COMPASS = "https://example.test/fixtures/compass"
BEACON = "https://example.test/fixtures/beacon"
LANTERN = "https://example.test/fixtures/lantern"
ALMANAC = "https://example.test/fixtures/almanac"
PILOT = "https://example.test/fixtures/pilot"
QUAY = "https://example.test/fixtures/quay"
MOLE = "https://example.test/fixtures/mole"

# The windows a web app's pages are drawn at, as a web render test writes them,
# by the `width` variant's value.
WEB = {"wide": {"width": 1440, "height": 900}, "narrow": {"width": 390, "height": 844}}


def main() -> None:
    # Here, not above: a script that starts from a fixture already drawn
    # (serve.py) takes no second to load a browser's driver.
    from playwright.sync_api import sync_playwright

    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--binary", default="target/debug/lightbox")
    parser.add_argument("--out", default="pictures/out")
    args = parser.parse_args()
    binary = Path(args.binary).resolve()
    out = Path(args.out).resolve()
    if not binary.is_file():
        sys.exit(f"pictures: no binary at {binary}: cargo build -p lightbox --features local,serve,remote")
    with place() as scratch, sync_playwright() as playwright:
        # No tile painted before its pictures are decoded: Chromium else
        # shows a large one blank, loaded or not, and paints it later.
        browser = playwright.chromium.launch(args=["--disable-checker-imaging"])
        fixture = Fixture(scratch, binary, browser)
        pages = fixture.build()
        # Seen before they changed: the change is outlined, and enlarged.
        fixture.looked(COMPASS, dict.fromkeys(["tides", "warnings", "welcome"], 1), "shots")
        fixture.looked(LANTERN, dict.fromkeys(["wide-light/front-latest", "wide-light/archive-years",
                                               "narrow-light/front-latest", "narrow-dark/front-latest"], 1))
        (scratch / "still").mkdir()
        still = Fixture(scratch / "still", binary, browser)
        still.still()
        shutil.rmtree(out, ignore_errors=True)
        picture(browser, fixture, still, pages, out)
        browser.close()
    keep(out)
    print(json.dumps({"pictures": str(out), "pages": len(pages)}))


@contextlib.contextmanager
def place():
    """The directory the store is built in, empty, and removed on leaving. It
    is one fixed place, as the batch pages name each worktree in it, so one run
    at a time has it: another waits here. The lock is a file beside it, never
    removed, and the system lets it go when the run's process ends, however it
    ends: no child inherits it."""
    scratch = Path("/tmp/lightbox-pictures").resolve()
    with open(f"{scratch}.lock", "w") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            print(f"pictures: another run has {scratch}; waiting for it to end", file=sys.stderr, flush=True)
            fcntl.flock(lock, fcntl.LOCK_EX)
        shutil.rmtree(scratch, ignore_errors=True)
        scratch.mkdir()
        try:
            yield scratch
        finally:
            shutil.rmtree(scratch, ignore_errors=True)


# Who submits the batch `keep` adds, as the store records it.
SUBMITTER = "lightbox pictures.py"


def keep(out: Path) -> None:
    """The pictures under `out` added to the `lightbox` on the PATH as one
    batch, as rollmind's and imealagent's render tests keep theirs: its
    absence or its refusal is one line on stderr, never the run's failure. A
    change no commit describes (ADR 0029) is."""
    lightbox = shutil.which("lightbox")
    if lightbox is None:
        print(f"pictures: no lightbox on the PATH; the pictures stay only in {out}", file=sys.stderr)
        return
    changed = uncommitted(out)
    if changed:
        print(f"pictures: the worktree has changes not committed ({', '.join(changed[:3])}): commit them and "
              f"run again, so the batch lands; the pictures stay only in {out}", file=sys.stderr)
        return
    try:
        done = subprocess.run([lightbox, "add", "--submitter", SUBMITTER, str(out)], capture_output=True, text=True)
    except OSError as error:
        print(f"pictures: lightbox did not keep {out}: {error}", file=sys.stderr)
        return
    said = " ".join((done.stdout + done.stderr).split())[:300]
    if done.returncode != 0:
        print(f"pictures: lightbox did not keep {out}: {said}", file=sys.stderr)
        return
    try:
        answer = json.loads(done.stdout)
        outcomes = {}
        for image in answer["images"]:
            outcomes[image["outcome"]] = outcomes.get(image["outcome"], 0) + 1
        counts = ", ".join(f"{n} {outcome}" for outcome, n in sorted(outcomes.items()))
        print(f"pictures: lightbox batch {answer['batch']} of {out}: {counts}", file=sys.stderr)
        undescribed = answer.get("undescribed")
    except (ValueError, KeyError, TypeError):
        print(f"pictures: lightbox added {out}, answering: {said}", file=sys.stderr)
        return
    if undescribed:
        sys.exit("pictures: kept, but no commit says what changed in these: commit a trailer `Screen-Change: <of>: <text>` "
                 f"for each and run again (`lightbox add --help`): {', '.join(undescribed)}")


def uncommitted(out: Path) -> list[str]:
    """What `git status` lists of the worktree `out` is in, what is under
    `out` aside, as `lightbox add` weighs it; none when git cannot say."""
    done = subprocess.run(["git", "-C", str(out), "status", "--porcelain", "--untracked-files=all", "--",
                           ":/", f":(exclude){out.resolve()}"], capture_output=True, text=True)
    return done.stdout.splitlines() if done.returncode == 0 else []


def environment(scratch: Path) -> dict:
    """What `lightbox` and git run with on the fixture at `scratch`, wherever
    it was copied to: nothing of whoever runs them."""
    return {
        "HOME": str(scratch / "home"),
        "PATH": f"{scratch / 'bin'}:/usr/bin:/bin",
        "LIGHTBOX_DB": str(scratch / "store" / "lightbox.db"),
        "GIT_CONFIG_GLOBAL": "/dev/null",
        "GIT_CONFIG_NOSYSTEM": "1",
        "GIT_CEILING_DIRECTORIES": str(scratch),
        "GIT_AUTHOR_NAME": "fixture",
        "GIT_AUTHOR_EMAIL": "fixture@example.test",
        "GIT_COMMITTER_NAME": "fixture",
        "GIT_COMMITTER_EMAIL": "fixture@example.test",
        # Fixed, so each commit is the same each run.
        "GIT_AUTHOR_DATE": f"{EPOCH} +0000",
        "GIT_COMMITTER_DATE": f"{EPOCH} +0000",
        "TZ": "UTC",
    }


class Fixture:
    """A store of invented projects, built with the binary under test."""

    def __init__(self, scratch: Path, binary: Path, browser) -> None:
        self.scratch = scratch
        self.binary = binary
        self.browser = browser
        self.bin = scratch / "bin"
        self.bin.mkdir()
        (scratch / "home").mkdir()
        self.env = environment(scratch)

    def run(self, args: list, cwd: Path | None = None, stdin: str | None = None) -> dict:
        done = subprocess.run(
            [str(self.binary), *args], cwd=cwd, env=self.env, input=stdin,
            capture_output=True, text=True,
        )
        if done.returncode != 0:
            sys.exit(f"pictures: lightbox {args}: {done.stdout}{done.stderr}")
        return json.loads(done.stdout)

    def git(self, repo: Path, *args: str) -> None:
        subprocess.run(["git", "-C", str(repo), *args], env=self.env, check=True, capture_output=True)

    def repo(self, name: str, origin: str) -> Path:
        repo = self.scratch / name
        repo.mkdir()
        self.git(repo, "init", "-q", "-b", "main")
        self.git(repo, "remote", "add", "origin", origin)
        self.git(repo, "commit", "-q", "--allow-empty", "-m", "first")
        return repo

    def screen(self, path: Path, screen: str, state: str, language: str, appearance: str, round_: int) -> None:
        """One invented app screen, drawn from fixed HTML at a phone's size
        and scale: 1206×2622, as an iPhone's render tests write."""
        path.parent.mkdir(parents=True, exist_ok=True)
        page = self.browser.new_page(viewport={"width": 402, "height": 874}, device_scale_factor=PHONE_SCALE,
                                     color_scheme=appearance)
        page.set_content(app_screen(screen, state, language, appearance, round_))
        page.screenshot(path=str(path))
        page.close()

    def tracker(self, checkouts: list) -> None:
        """A stand-in `factorium` that lists `checkouts` and files each issue,
        numbered from 41, its title and body kept in `scratch/filed`, open
        until its number is a line of `scratch/closed`; a comment on one is
        its number, a line of `scratch/commented`. Filing and commenting fail
        while `scratch/fail` is there. It finds them from where it is itself,
        so a copy of the fixture files into the copy."""
        self.filed = self.scratch / "filed"
        self.filed.mkdir()
        (self.scratch / "closed").touch()
        (self.scratch / "commented").touch()
        (self.scratch / "checkouts.json").write_text(json.dumps(checkouts))
        script = """#!/bin/sh
at=$(dirname "$0")/..
case "$1 $2" in
    "checkout list") cat "$at/checkouts.json" ;;
    "issue add")
        if test -f "$at/fail"; then echo "the daemon is not running" >&2; exit 3; fi
        n=$(($(ls "$at/filed" | wc -l) + 41))
        { echo "$4"; cat; } > "$at/filed/$n"
        echo '{"number": '$n'}' ;;
    "issue list")
        rows=
        for n in $(ls "$at/filed"); do
            if ! grep -qx $n "$at/closed"; then rows="$rows${rows:+, }{\\"number\\": $n}"; fi
        done
        echo "[$rows]" ;;
    "issue comment")
        if test -f "$at/fail"; then echo "the daemon is not running" >&2; exit 3; fi
        if grep -qx $4 "$at/closed"; then echo '{"error": {"code": "closed", "message": "it is closed"}}'; exit 1; fi
        echo $4 >> "$at/commented"
        echo '{"number": '$4'}' ;;
    # Asked only after a comment failed, and one that failed is not there.
    "issue show") echo '{"comments": []}' ;;
    *) exit 2 ;;
esac
"""
        stand_in = self.bin / "factorium"
        stand_in.write_text(script)
        stand_in.chmod(0o755)

    def build(self) -> list:
        """The store, and each page to picture: `(page, state, path, draft,
        action)`, `action` what a person does on the page first (`ACTIONS`)."""
        harbor = self.repo("harbor", HARBOR)
        ledger = self.repo("ledger", LEDGER)
        compass = self.repo("compass", COMPASS)
        beacon = self.repo("beacon", BEACON)
        lantern = self.repo("lantern", LANTERN)
        almanac = self.repo("almanac", ALMANAC)
        pilot = self.repo("pilot", PILOT)
        self.tracker([{"name": "harbor", "path": str(harbor), "base": "main"}])
        flows = {"kind": "lightbox.flows", "version": 1, "flows": [
            {"name": "Check today's tide", "description": "A sailor opens Harbor and reads the next high water",
             "steps": [
                 {"name": "Open", "description": "The first screen, before signing in", "screen": "home", "state": "start"},
                 {"name": "Signed in", "description": "Home with the sailor's own harbour", "screen": "home", "state": "signed-in"},
                 {"name": "Tides", "description": "The day's tides, high and low", "screen": "tides", "state": "list"},
             ]},
            {"name": "Set an alert", "description": "A sailor asks to be told before low water",
             "steps": [
                 {"name": "Settings", "description": "Where alerts are turned on", "screen": "settings", "state": "default"},
                 {"name": "Alert on", "description": "The alert, set for an hour before", "screen": "alerts", "state": "on"},
             ]},
        ]}
        (harbor / "lightbox.flows.json").write_text(json.dumps(flows))
        states = [("home", "start"), ("home", "signed-in"), ("tides", "list"), ("tides", "empty"), ("settings", "default")]
        variants = [(language, appearance) for language in ("en", "ja") for appearance in APPEARANCES]
        out = harbor / "render"

        def render(round_of, manifest_variant=lambda path, variant: variant) -> None:
            images = {}
            for screen, state in states:
                for language, appearance in variants:
                    path = f"{language}-{appearance}/{screen}-{state}.png"
                    self.screen(out / path, screen, state, language, appearance, round_of(screen, state))
                    variant = {"language": language, "appearance": appearance}
                    images[path] = {"screen": screen, "state": state, "variants": manifest_variant(path, variant),
                                    "scale": PHONE_SCALE}
            (out / "lightbox.json").write_text(json.dumps({"kind": "lightbox.manifest", "version": 1, "images": images}))

        # Batch 1, on main: every screen state.
        render(lambda screen, state: 1)
        first = self.run(["add", "--submitter", "harbor render test", str(out)], cwd=harbor)
        # Batch 2, on proving: home signed in and the tides list change,
        # and the picture at a dark settings path was rendered light: a clash.
        self.git(harbor, "checkout", "-q", "-b", "proving")
        self.git(harbor, "commit", "-q", "--allow-empty", "-m", "tides")

        def clashed(path, variant):
            if path == "en-dark/settings-default.png":
                return {"language": "en", "appearance": "light"}
            return variant

        changed = {("home", "signed-in"), ("tides", "list")}
        render(lambda screen, state: 2 if (screen, state) in changed else 1, clashed)
        self.screen(out / "en-dark/settings-default.png", "settings", "default", "en", "light", 1)
        second = self.run(["add", "--submitter", "harbor render test", str(out)], cwd=harbor)
        # Batch 3: pictures no manifest names, grouped by their folder.
        loose = harbor / "docs"
        self.screen(loose / "store/listing-1.png", "tides", "list", "en", "light", 2)
        self.screen(loose / "store/listing-2.png", "home", "signed-in", "en", "light", 2)
        self.screen(harbor / "icon.png", "home", "start", "en", "dark", 1)
        third = self.run(["add", "--submitter", "felix", str(loose), str(harbor / "icon.png")], cwd=harbor)
        # The ledger project: one batch of loose pictures, its review
        # undelivered, no checkout being its.
        for n, (screen, state) in enumerate([("tides", "empty"), ("settings", "default")]):
            self.screen(ledger / f"screens/{screen}.png", screen, state, "en", "light", n + 1)
        fourth = self.run(["add", "--submitter", "ledger agent", str(ledger / "screens")], cwd=ledger)

        image = self.images()
        # The variant the desk and the flows show, so a flow's step leads to its comments.
        signed_in_path = "render/en-light/home-signed-in.png"
        signed_in = image[(HARBOR, signed_in_path)]
        tides = image[(HARBOR, "render/en-light/tides-list.png")]
        review = {"kind": "lightbox.review", "version": 1, "batch": second["batch"],
                  "summary": "The tides read well; home crowds the harbour name.",
                  "images": [
                      {"image": signed_in, "version": 2, "verdict": "needs_change", "comments": [
                          {"geometry": {"shape": "point", "x": 240, "y": 370}, "text": "The harbour name is clipped"},
                          {"geometry": {"shape": "region", "x": 80, "y": 1200, "width": 1040, "height": 480},
                           "text": "Too much space under the next tide"},
                      ]},
                      {"image": tides, "version": 2, "verdict": "pass", "comments": []},
                  ]}
        submitted = self.run(["submit", "-"], stdin=json.dumps(review))
        self.run(["done", str(submitted["comments"][0]), "--note", "Shortened to the harbour's own name"])
        ledger_image = image[(LEDGER, "screens/tides.png")]
        self.run(["submit", "-"], stdin=json.dumps({
            "kind": "lightbox.review", "version": 1, "batch": fourth["batch"],
            "summary": "The empty state needs a way forward.",
            "images": [{"image": ledger_image, "version": 1, "verdict": "needs_change", "comments": []}]}))
        # Batch 5: home signed in again, after the review: its third version.
        render(lambda screen, state: 3 if (screen, state) == ("home", "signed-in") else (2 if (screen, state) in changed else 1),
               clashed)
        self.screen(out / "en-dark/settings-default.png", "settings", "default", "en", "light", 1)
        fifth = self.run(["add", "--submitter", "harbor render test", str(out)], cwd=harbor)
        # The compass project: a picture passed, then changed, beside a new
        # one, one changed by a word and one changed whole, in a batch an
        # agent waits on (`lightbox review`).
        shots = compass / "shots"
        self.screen(shots / "tides.png", "tides", "list", "en", "light", 1)
        self.screen(shots / "warnings.png", "settings", "default", "en", "light", 1)
        self.screen(shots / "welcome.png", "home", "start", "en", "light", 1)
        sixth = self.run(["add", "--submitter", "compass agent", str(shots)], cwd=compass)
        compass_tides = self.images()[(COMPASS, "shots/tides.png")]
        self.run(["submit", "-"], stdin=json.dumps({
            "kind": "lightbox.review", "version": 1, "batch": sixth["batch"], "summary": "Good.",
            "images": [{"image": compass_tides, "version": 1, "verdict": "pass", "comments": []}]}))
        self.screen(shots / "tides.png", "tides", "list", "en", "light", 2)
        self.screen(shots / "home.png", "home", "signed-in", "en", "light", 1)
        self.screen(shots / "warnings.png", "settings", "default", "en", "light", 3)
        self.screen(shots / "welcome.png", "home", "start", "en", "dark", 1)
        seventh = self.run(["add", "--submitter", "compass agent", str(shots)], cwd=compass)
        self.beacon(beacon)
        self.lantern(lantern)
        # What agents expect (ADR 0013): of the harbor project, one about a
        # picture; of the almanac project, which has no picture at all.
        self.expects(harbor, "The tides say which harbour they are of",
                     "Flow *Check today's tide*, step 3: the list names no harbour,\nso a sailor with two cannot tell them apart.",
                     "--image", "render/en-light/tides-list.png", "--version", "2")
        self.expects(harbor, "An alert can be turned off where it was turned on", "Flow *Set an alert*: no step turns it off.")
        self.expects(almanac, "A year's moons fit one page", "Twelve months, four phases each.")
        # One the person judged before: ignored, with why.
        judged = self.expects(harbor, "A tide is told by a bell", "Flow *Check today's tide*: no sound at high water.")
        self.run(["submit", "-"], stdin=json.dumps({
            "kind": "lightbox.review", "version": 1, "batch": None, "summary": "", "images": [],
            "texts": [{"text": judged, "verdict": "ignore", "note": "A harbour is loud enough"}]}))
        eighth = self.pilot(pilot)
        self.expects(pilot, "A chart says when it was surveyed", "Flow *Read a chart*: no step says the year.")
        self.fix_times(awaited=[seventh["batch"], eighth])
        # What was filed so far is done with: the next review is a new issue.
        (self.scratch / "closed").write_text("".join(f"{issue.name}\n" for issue in self.filed.iterdir()))

        projects = self.project_ids()
        harbor_id, ledger_id, compass_id = projects[HARBOR], projects[LEDGER], projects[COMPASS]
        beacon_id, almanac_id = projects[BEACON], projects[ALMANAC]
        versions = {(row["image"], row["seq"]): row for row in self.run(["db", "export"])["tables"]["versions"]}

        def commented(image_id, path, title, seq, batch, comments):
            """A version in the project's draft, as the pages keep it."""
            row = versions[(image_id, seq)]
            return {f"{image_id}:{seq}": {"image": image_id, "version": seq, "verdict": None, "comments": comments,
                                          "batch": batch, "path": path, "title": title, "sha256": row["sha256"],
                                          "width": row["width"], "height": row["height"]}}

        # The harbor project's one draft (page.js), as the pages keep it: a
        # few records, then many.
        signed_in_step, tides_step = "Check today's tide, Signed in", "Check today's tide, Tides"
        draft = {"project": harbor_id, "name": "harbor",
                 "summary": "Closer; one more pass on the header.", "texts": {},
                 "images": commented(signed_in, signed_in_path, signed_in_step, 3, fifth["batch"], [
                     {"geometry": {"shape": "point", "x": 600, "y": 160}, "text": "Centre the title"},
                     {"geometry": {"shape": "region", "x": 64, "y": 560, "width": 1076, "height": 360},
                      "text": "This card could be one line"}])}
        many = dict(draft, images={
            **draft["images"],
            **commented(image[(HARBOR, "render/ja-light/tides-list.png")], "render/ja-light/tides-list.png", tides_step, 2,
                        second["batch"], [
                            {"geometry": {"shape": "region", "x": 40, "y": 300, "width": 1120, "height": 900},
                             "text": "The rows sit too close in Japanese"},
                            {"geometry": {"shape": "point", "x": 1100, "y": 90}, "text": "Is this the right symbol?"}]),
        })
        # The text items judged, one of them with no reason yet.
        texts = [row for row in self.run(["db", "export"])["tables"]["texts"] if row["project"] == harbor_id]
        agreed = dict(draft, summary="", images={}, texts={
            str(row["id"]): {"text": row["id"], "verdict": verdict, "note": "", "title": row["title"]}
            for row, verdict in zip(texts, ("accept", "ignore"))})
        assert first["batch"] < second["batch"] < third["batch"]
        lantern_id, pilot_id = projects[LANTERN], projects[PILOT]

        def desk(project: int, card: str, step: int = 1, state: int = 1) -> str:
            """The desk's address of a picture: card `card` of `project`,
            its step `step` and that step's state `state`."""
            return "/?" + urllib.parse.urlencode({"project": project, "card": card, "step": step, "state": state})

        tide = "flow:Check today's tide"
        log = "flow:Read the log"
        shots_card = "directory:shots"
        # A picture of the batch an agent waits on, and the draft that passes it.
        sent = f"/?batch={eighth}&" + urllib.parse.urlencode({"card": "flow:Share a chart", "step": 2})
        chart_sent = commented(self.images()[(PILOT, "render/chart-sent.png")], "render/chart-sent.png", "Share a chart, Chart sent",
                               2, eighth, [])
        passed = {"project": pilot_id, "name": "pilot", "summary": "", "texts": {},
                  "images": {key: dict(one, verdict="pass") for key, one in chart_sent.items()}}
        return [
            # What `/` opens first, the list with a card in each group, and
            # the switcher over it, another project having something new.
            ("desk", "every-group", "/", None, None),
            ("desk", "unfolded", f"/?project={pilot_id}", None, "unfold"),
            ("desk", "switcher", "/", None, "switch"),
            ("desk", "in-chinese", desk(pilot_id, "flow:Share a chart", 2), None, None),
            ("receipt", "in-chinese", desk(harbor_id, tide, 2), many, "submit"),
            # Each level, then both marks; "versions" is a picture commented on.
            ("desk", "never-looked-at", desk(pilot_id, "flow:Mark a buoy", 2), None, None),
            ("desk", "looked-at", desk(pilot_id, "flow:Mark a buoy", 1), None, None),
            ("desk", "aligned", desk(pilot_id, "flow:Plot a course", 1), None, None),
            ("desk", "acted-on", desk(pilot_id, "flow:Share a chart", 2), None, None),
            ("desk", "changed", desk(pilot_id, "flow:Measure a depth", 2), None, None),
            ("desk", "versions", desk(harbor_id, tide, 2), None, None),
            ("desk", "undelivered", f"/?project={ledger_id}", None, None),
            ("desk", "other-states", desk(harbor_id, tide, 3, 2), None, None),
            ("desk", "new", desk(lantern_id, log, 3), None, None),
            ("desk", "no-visible-change", desk(lantern_id, log, 2), None, None),
            ("desk", "gap", desk(lantern_id, log, 4), None, None),
            ("desk", "web", desk(lantern_id, log, 1), None, None),
            ("desk", "side-by-side", desk(lantern_id, log, 1), None, "side-by-side"),
            ("desk", "small-change", desk(compass_id, shots_card, 3), None, None),
            ("desk", "whole-change", desk(compass_id, shots_card, 4), None, None),
            ("desk", "held", desk(compass_id, shots_card, 3), None, "hold"),
            ("desk", "commented", desk(harbor_id, tide, 2), many, None),
            ("desk", "unsent", f"/?project={pilot_id}", many, None),
            ("receipt", "desk", desk(harbor_id, tide, 2), many, "submit"),
            ("desk", "texts", desk(harbor_id, "texts"), None, None),
            ("desk", "texts-judged", desk(harbor_id, "texts"), agreed, None),
            ("desk", "only-texts", f"/?project={almanac_id}", None, None),
            ("desk", "clashes", desk(harbor_id, "clashes"), None, None),
            ("receipt", "texts", desk(harbor_id, "texts"), dict(agreed, texts=dict(list(agreed["texts"].items())[:1])), "submit"),
            ("desk", "languages", desk(harbor_id, tide), None, "picker"),
            ("desk", "narrow", desk(lantern_id, log, 1), None, None),
            ("desk", "narrow-dark", desk(lantern_id, log, 1), None, None),
            ("desk", "only-in-dark", desk(lantern_id, log, 3, 2), None, None),
            ("desk", "with-deleted", f"/?project={beacon_id}", None, None),
            ("desk", "deleted", f"/?project={beacon_id}", None, "deleted"),
            ("desk", "judged", desk(harbor_id, "texts"), None, "judged"),
            # Nothing deleted, and no text item.
            ("desk", "neither", desk(compass_id, shots_card), None, None),
            # One batch alone: one an agent waits on, and one none does.
            ("desk", "batch-awaited", f"/?batch={eighth}", None, None),
            ("desk", "batch", f"/?batch={second['batch']}", None, None),
            ("desk", "batch-all", f"/?batch={second['batch']}&all=1", None, None),
            ("desk", "two-languages", desk(harbor_id, tide, 2), None, "picker"),
            # A comment drawn, written and saved; the review folded, and as
            # a phone's sheet; a batch's, its summary being written.
            ("desk", "drawing", desk(harbor_id, tide, 2), None, "drawing"),
            ("desk", "writing", desk(harbor_id, tide, 2), None, "writing"),
            ("desk", "saved", desk(harbor_id, tide, 2), None, "saved"),
            ("desk", "folded", desk(harbor_id, tide, 2), many, "fold"),
            ("desk", "sheet", desk(harbor_id, tide, 2), many, "sheet"),
            ("desk", "batch-summary", sent, None, "summarize"),
            ("desk", "batch-judged", sent, passed, None),
            ("receipt", "awaited", sent, passed, "submit"),
            ("desk", "looked-again", desk(pilot_id, "flow:Share a chart", 2), None, "look"),
            ("receipt", "one", desk(harbor_id, tide, 2), draft, "submit"),
            ("receipt", "joined", desk(harbor_id, tide, 2), draft, "join"),
            ("receipt", "some-unsent", desk(harbor_id, tide, 2), many, "submit-one"),
            ("receipt", "undelivered", f"/?project={ledger_id}", None, "receipt"),
        ]

    def expects(self, repo: Path, title: str, body: str, *about: str) -> int:
        """A text item of the project `repo` is, `about` one of its versions: its id."""
        return self.run(["add-text", "--title", title, "--body", body, "--submitter", "trot-cli", *about], cwd=repo)["text"]

    def beacon(self, repo: Path) -> None:
        """The beacon project: a run of every screen, then one whose tests and
        flow file dropped a flow, a step, two screen states and a loose
        picture."""
        step = lambda name, screen, state: {"name": name, "description": f"The {screen} screen, {state}",
                                            "screen": screen, "state": state}
        find = {"name": "Find a light", "description": "A sailor looks up a lighthouse",
                "steps": [step("Open", "home", "signed-in"), step("Tides", "tides", "list")]}
        join = {"name": "Join", "description": "A sailor opens the app and signs in",
                "steps": [step("Welcome", "home", "start"), step("Signed in", "home", "signed-in")]}
        out = repo / "render"

        def render(states: list, loose: list, flows: list) -> None:
            shutil.rmtree(out, ignore_errors=True)
            images = {}
            for screen, state in states:
                for language in ("en", "ja"):
                    path = f"{language}/{screen}-{state}.png"
                    self.screen(out / path, screen, state, language, "light", 1)
                    images[path] = {"screen": screen, "state": state, "variants": {"language": language},
                                    "scale": PHONE_SCALE}
            for n, name in enumerate(loose):
                self.screen(out / f"store/{name}.png", "tides", "list", "en", "dark", n + 1)
            (out / "lightbox.json").write_text(json.dumps({"kind": "lightbox.manifest", "version": 1, "images": images}))
            (repo / "lightbox.flows.json").write_text(json.dumps({"kind": "lightbox.flows", "version": 1, "flows": flows}))
            self.git(repo, "commit", "-q", "--allow-empty", "-m", f"{len(states)} states")
            self.run(["add", "--submitter", "beacon render test", str(out)], cwd=repo)

        render([("home", "start"), ("home", "signed-in"), ("tides", "list"), ("tides", "empty")],
               ["listing-1", "listing-2"], [find, join])
        render([("home", "signed-in")], ["listing-1"], [dict(find, steps=find["steps"][:1])])

    def charts(self, repo: Path, flows: dict, drawn: dict, stray: tuple | None = None) -> int:
        """A run of `repo`'s tests, an app of charts: `flows`, each by its
        name its steps' names, and a picture of each step in `drawn`, by its
        state the round it is drawn at; `stray`, when given, the appearance
        and the round of the picture at one more path, a state of no flow. Its
        batch."""
        out = repo / "render"
        shutil.rmtree(out, ignore_errors=True)
        out.mkdir()
        slug = lambda name: name.lower().replace(" ", "-")
        (repo / "lightbox.flows.json").write_text(json.dumps({"kind": "lightbox.flows", "version": 1, "flows": [
            {"name": name, "description": f"A pilot wants to {name.lower()}", "steps": [
                {"name": step, "description": f"{step}, as the pilot sees it", "screen": slug(name), "state": slug(step)}
                for step in steps]} for name, steps in flows.items()]}))
        images = {}

        def draw(path: str, screen: str, state: str, appearance: str, round_: int) -> None:
            page = self.browser.new_page(viewport=WEB["wide"])
            page.set_content(chart_page(screen, state, round_))
            page.screenshot(path=str(out / path))
            page.close()
            images[path] = {"screen": screen, "state": state, "variants": {"appearance": appearance}, "scale": 1}

        for name, steps in flows.items():
            for step in filter(lambda step: slug(step) in drawn, steps):
                draw(f"{slug(step)}.png", slug(name), slug(step), "light", drawn[slug(step)])
        if stray:
            draw("legend.png", "legend", "open", *stray)
        (out / "lightbox.json").write_text(json.dumps({"kind": "lightbox.manifest", "version": 1, "images": images}))
        said = {"depth-shown": "The depth at low water now stands first, over the channels, so it is read without looking for it.",
                "chart-sent": "The screen names the mate the chart was sent to."}
        told = [f"Screen-Change: {slug(name)}/{slug(step)}: {said[slug(step)]}"
                for name, steps in flows.items() for step in steps if drawn.get(slug(step)) == 2]
        self.git(repo, "commit", "-q", "--allow-empty", "-m", "\n".join(["charts", "", *told]))
        return self.run(["add", "--submitter", "chart render test", str(out)], cwd=repo)["batch"]

    def looked(self, origin: str, looks: dict, out: str = "render") -> None:
        """The person's looks at the project `origin`: at the first version
        of each picture in `looks`, by its name under `out`, as many as it
        says, an hour apart."""
        image = self.images()
        for name, times in looks.items():
            for n in range(times):
                self.run(["look", str(image[(origin, f"{out}/{name}.png")]), "--version", "1",
                          "--at", str(EPOCH + 3600 * (8 + n))])

    def pilot(self, repo: Path) -> int:
        """The pilot project, a card in each group of the desk's list, the
        flow file in the other order; one flow dropped, one no test draws yet,
        a clash, and a batch an agent waits on, which it answers."""
        flows = {"Plot a course": ["Start point", "End point"], "Read a chart": ["Whole chart", "Close in"],
                 "Fold a chart": ["Folded"], "Mark a buoy": ["Pick a buoy", "Buoy marked"],
                 "Measure a depth": ["Pick a place", "Depth shown"], "Share a chart": ["Pick a mate", "Chart sent"]}
        steps = [step.lower().replace(" ", "-") for name, steps in flows.items() if name != "Fold a chart" for step in steps]
        first = self.charts(repo, {**flows, "Print a chart": ["Printed"]}, dict.fromkeys([*steps, "printed"], 1), ("dark", 1))
        self.looked(PILOT, {"start-point": 3, "end-point": 3, "whole-chart": 3, "close-in": 1, "pick-a-buoy": 1,
                            "pick-a-place": 1, "depth-shown": 1, "pick-a-mate": 1, "chart-sent": 1})
        sent = self.run(["submit", "-"], stdin=json.dumps({
            "kind": "lightbox.review", "version": 1, "batch": first, "summary": "", "images": [
                {"image": self.images()[(PILOT, "render/chart-sent.png")], "version": 1, "verdict": "needs_change", "comments": [
                    {"geometry": {"shape": "region", "x": 340, "y": 210, "width": 760, "height": 60},
                     "text": "Say who it was sent to"}]}]}))
        self.run(["done", str(sent["comments"][0]), "--note", "It names the mate it was sent to"])
        return self.charts(repo, flows, {**dict.fromkeys(steps, 1), "depth-shown": 2, "chart-sent": 2}, ("light", 2))

    def still(self) -> None:
        """Two projects where nothing is new, every flow aligned."""
        for name, origin in (("quay", QUAY), ("mole", MOLE)):
            self.charts(self.repo(name, origin), {"Plot a course": ["Start point", "End point"], "Read a chart": ["Whole chart"]},
                        dict.fromkeys(["start-point", "end-point", "whole-chart"], 1))
            self.looked(origin, {"start-point": 3, "end-point": 4, "whole-chart": 3})
        self.fix_times(awaited=[])

    def lantern(self, repo: Path) -> None:
        """The lantern project, a web app's pages at a window's size: its
        front page changed, its archive changed by a shade no eye finds, its
        entry page new, and its search page, a step no test draws. Each is
        drawn wide and narrow, light and dark, but the entry read by night,
        only in the dark."""
        flows = {"kind": "lightbox.flows", "version": 1, "flows": [
            {"name": "Read the log", "description": "A keeper opens the log and finds a night's entry",
             "steps": [
                 {"name": "Front page", "description": "The latest nights, newest first", "screen": "front", "state": "latest"},
                 {"name": "Archive", "description": "Every month, by year", "screen": "archive", "state": "years"},
                 {"name": "Entry", "description": "One night's entry, whole", "screen": "entry", "state": "open"},
                 {"name": "Search", "description": "Entries that name a ship", "screen": "search", "state": "results"},
             ]}]}
        (repo / "lightbox.flows.json").write_text(json.dumps(flows))
        out = repo / "render"

        def render(round_: int, states: list) -> None:
            images = {}
            for screen, state in states:
                for width, window in WEB.items():
                    for appearance in APPEARANCES if state != "night" else ("dark",):
                        path = f"{width}-{appearance}/{screen}-{state}.png"
                        (out / path).parent.mkdir(exist_ok=True)
                        page = self.browser.new_page(viewport=window)
                        page.set_content(web_page(screen, appearance, round_))
                        page.screenshot(path=str(out / path))
                        page.close()
                        images[path] = {"screen": screen, "state": state,
                                        "variants": {"width": width, "appearance": appearance}, "scale": 1}
            (out / "lightbox.json").write_text(json.dumps({"kind": "lightbox.manifest", "version": 1, "images": images}))
            self.git(repo, "commit", "-q", "--allow-empty", "-m", f"round {round_}" + (
                "\n\nScreen-Change: front: A new night stands first in the log." if round_ == 2 else ""))
            self.run(["add", "--submitter", "lantern render test", str(out)], cwd=repo)

        out.mkdir()
        render(1, [("front", "latest"), ("archive", "years")])
        render(2, [("front", "latest"), ("archive", "years"), ("entry", "open"), ("entry", "night")])

    @contextlib.contextmanager
    def copied(self):
        """A copy of the store, served, and what is filed meanwhile undone."""
        store = Path(self.env["LIGHTBOX_DB"])
        copy = self.scratch / "copy"
        before = set(self.filed.iterdir())
        shutil.copytree(store.parent, copy)
        try:
            with Served(self, dict(self.env, LIGHTBOX_DB=str(copy / store.name))) as served:
                yield served
        finally:
            shutil.rmtree(copy)
            for issue in set(self.filed.iterdir()) - before:
                issue.unlink()

    def images(self) -> dict:
        export = self.run(["db", "export"])["tables"]
        origin = {row["id"]: row["origin"] for row in export["projects"]}
        return {("https://" + origin[row["project"]], row["path"]): row["id"] for row in export["images"]}

    def project_ids(self) -> dict:
        export = self.run(["db", "export"])["tables"]
        return {"https://" + row["origin"]: row["id"] for row in export["projects"]}

    def fix_times(self, awaited: list) -> None:
        """Every time the store holds but a look's, given as it is made,
        fixed: a batch an hour after the one before it, a review twenty
        minutes after its batch, what was done of it twenty more, the text
        items from twelve hours on; and the batches `awaited` awaited."""
        store = sqlite3.connect(self.env["LIGHTBOX_DB"])
        store.execute(f"UPDATE batches SET created_at = {EPOCH} + 3600 * id")
        store.execute("UPDATE reviews SET submitted_at = 1200 + coalesce((SELECT created_at FROM batches b WHERE b.id = batch),"
                      f" {EPOCH} + 3600 * 16) WHERE submitted_at IS NOT NULL")
        for of in ("comments", "verdicts"):
            store.execute(f"UPDATE {of} SET done_at = 1200 + (SELECT submitted_at FROM reviews r WHERE r.id = review)"
                          " WHERE done_at IS NOT NULL")
        store.execute(f"UPDATE texts SET created_at = {EPOCH} + 3600 * (12 + id)")
        store.commit()
        store.close()
        for batch in awaited:
            self.await_review(batch)

    def await_review(self, batch: int) -> None:
        """Batch `batch` awaited, its review open, as `lightbox review`
        leaves it while it waits for the person."""
        store = sqlite3.connect(self.env["LIGHTBOX_DB"])
        store.execute("UPDATE batches SET awaited = 1 WHERE id = ?", (batch,))
        store.execute("INSERT INTO reviews (batch, summary, submitted_at, delivery) VALUES (?, '', NULL, 'pending')",
                      (batch,))
        store.commit()
        store.close()


def picture(browser, fixture: Fixture, still: Fixture, pages: list, out: Path) -> None:
    """Each page pictured at each width and appearance, with its manifest:
    `pages` on the store of `fixture`, then the desk of `still`, where all is
    aligned and nothing new, and of a store with nothing in it; one that scrolls sideways,
    or whose key buttons are taller than its strip of steps, ends the run, named."""
    images = {}
    empty = dict(fixture.env, LIGHTBOX_DB=str(fixture.scratch / "empty" / "lightbox.db"))
    with Served(fixture, fixture.env) as served, Served(fixture, empty) as bare, Served(still, still.env) as quiet:
        measured(served.url)
        elsewhere = {"empty": bare, "all-aligned": quiet}
        for page, state, path, draft, action in [*pages, ("desk", "all-aligned", "/", None, "unfold"),
                                                 ("desk", "empty", "/", None, None)]:
            fixture.run(["languages", *CHOSEN.get(state, ["--every"])])
            shown, shade = SWITCHED.get(state, ("wide", "light"))
            fixture.run(["display", "--width", shown, "--appearance", shade, "--language", "zh" if state == "in-chinese" else "en"])
            url = elsewhere.get(state, served).url + path
            for width, pixels in WIDTHS.items():
                for appearance in APPEARANCES:
                    name = f"{width}-{appearance}/{page}-{state}.png"
                    if page == "receipt" or action == "look":
                        # Written on a store of its own, so each picture is
                        # of the same write and no other page has it.
                        with fixture.copied() as own:
                            shoot(browser, own.url + path, pixels, appearance, draft, action, out / name)
                    else:
                        shoot(browser, url, pixels, appearance, draft, action, out / name)
                    images[name] = {"screen": page, "state": state,
                                    "variants": {"width": width, "appearance": appearance}}
    (out / "lightbox.json").write_text(json.dumps({"kind": "lightbox.manifest", "version": 1, "images": images}, indent=1))


def measured(url: str) -> None:
    """Waits until `serve` at `url` has measured how much each changed
    picture of the desk differs (ADR 0020), which it does apart once a
    page first shows it: at most 30 seconds, then the pages say what is
    known."""
    def desk(query: str = "") -> dict:
        return json.loads(urllib.request.urlopen(url + "/api/" + query).read())

    def known(project: dict) -> bool:
        cards = desk(f"?project={project['id']}")["open"]["cards"]
        return all("said" in picture for card in cards for step in card["steps"] for state in step["states"]
                   for picture in state["pictures"] + state.get("folded", []) if picture["alignment"].get("mark") == "changed")

    projects = desk()["projects"]
    for _ in range(60):
        if all([known(project) for project in projects]):
            return
        time.sleep(0.5)


# The languages chosen while a page in this state is pictured; else every one.
CHOSEN = {"languages": ["en"], "two-languages": ["ja", "en"]}


# The width and the appearance the desk's switches are at while a page in this
# state is pictured; else wide and light, as before any choice.
SWITCHED = {"narrow": ("narrow", "light"), "narrow-dark": ("narrow", "dark")}


def drag(page, finish: bool, save: bool = False, comment: str = "The tide times could be larger",
         down: float = 0.3) -> None:
    """A box dragged across the commented picture, from `down` its left
    side to the right; let go and `comment` typed if `finish`, and
    saved if `save`."""
    box = page.locator(".annotate img").bounding_box()
    page.mouse.move(box["x"] + box["width"] * 0.1, box["y"] + box["height"] * down)
    page.mouse.down()
    page.mouse.move(box["x"] + box["width"] * 0.85, box["y"] + box["height"] * (down + 0.12), steps=8)
    if finish:
        page.mouse.up()
        page.keyboard.type(comment)
    if save:
        page.keyboard.press("Enter")


def submit(page, refused: bool = False) -> None:
    """The draft submitted, its receipt over the page; with `refused`, the
    first of its reviews refused."""
    if refused:
        answer = {"status": 500, "content_type": "application/json", "body": '{"error": "the store is locked"}'}
        page.route("**/api/submit", lambda route: route.fulfill(**answer), times=1)
    page.locator("aside#review button.submit").click()
    page.wait_for_selector("dialog.receipts[open]")


def join(page) -> None:
    """The draft submitted while the issue of a review sent just before it is
    under way."""
    page.evaluate("""async () => {
        const key = Object.keys(localStorage).find((one) => one.startsWith("lightbox-draft-"));
        const [{ batch }] = Object.values(JSON.parse(localStorage.getItem(key)).images);
        const request = { command: "submit", review: { batch, summary: "The header first.", images: [] } };
        const answer = await fetch("/api/submit", { method: "POST", body: JSON.stringify(request) });
        if (!answer.ok) throw new Error(await answer.text());
    }""")
    submit(page)


def summarize(page, summary: str) -> None:
    """The review's summary written: in the column where a draft has it
    there, else started by submitting the review an agent waits on."""
    folded = page.locator("aside#review details.summary")
    if not folded.is_visible():
        page.locator(".asks button.submit").click()
    elif folded.get_attribute("open") is None:
        folded.locator("summary").click()
    folded.locator("textarea").fill(summary)


def receipt(page) -> None:
    """The receipt of the first undelivered review the list holds, opened;
    on a phone, where a card has the window, from the list."""
    if page.locator(".work .back").is_visible():
        page.locator(".work .back").click()
    page.locator("#reviews button.submitted").first.click()
    page.wait_for_selector("dialog.receipts[open]")


def unfold(page, fold: str, row: str) -> None:
    """The list's `fold` unfolded, what it holds read; on a phone, where a
    card has the window, from the list."""
    if page.locator(".work .back").is_visible():
        page.locator(".work .back").click()
    page.locator(f".list details.{fold} > summary").click()
    page.wait_for_selector(f".list details.{fold} {row}")


def deleted(page) -> None:
    """What is deleted unfolded, and the first picture of it opened."""
    unfold(page, "gone", "a.listed")
    page.locator(".list details.gone a[href*='gone%3A']", has_text="listing-2.png").click()


def look(page) -> None:
    """The picture open looked at, as the desk's script says it once its two
    seconds are over, and the page loaded again."""
    page.evaluate("""async () => {
        const view = await (await fetch("/api/" + location.search)).json();
        const asked = new URLSearchParams(location.search);
        const card = view.open.cards.find(({ key }) => key === asked.get("card"));
        const [picture] = card.steps[asked.get("step") - 1].states[0].pictures;
        const request = { command: "look", image: picture.image, version: picture.version.seq, at: Math.floor(Date.now() / 1000) };
        const answer = await fetch("/api/look", { method: "POST", body: JSON.stringify(request) });
        if (!answer.ok) throw new Error(await answer.text());
    }""")
    page.reload()


# What a person does on a page before it is pictured: a box being drawn on
# the commented picture, its comment being written, then saved, the review
# column folded on a wide window, or opened as a sheet on a narrow one (each
# pictured as it is at the other width), the languages to choose from opened,
# the drafts sent, or sent once another review was, a summary written with nothing else, a submitted review's
# receipt opened, the picture looked at; the aligned unfolded, the switcher opened, the
# baseline set beside this version, or held in its place.
ACTIONS = {
    "drawing": lambda page: drag(page, finish=False),
    "writing": lambda page: drag(page, finish=True),
    "saved": lambda page: drag(page, finish=True, save=True),
    "fold": lambda page: page.locator("aside#review button.fold").click() if page.viewport_size["width"] >= 960 else None,
    "sheet": lambda page: page.locator("aside#review button.unsent").click() if page.viewport_size["width"] < 960 else None,
    "submit": submit,
    "join": join,
    "submit-one": lambda page: submit(page, refused=True),
    "summarize": lambda page: summarize(page, "All of it reads well."),
    "receipt": receipt,
    "look": look,
    "unfold": lambda page: page.locator(".desk details.group > summary").first.click(),
    "deleted": deleted,
    "judged": lambda page: unfold(page, "judged", "li"),
    "switch": lambda page: page.keyboard.press("g"),
    "side-by-side": lambda page: page.keyboard.press("b"),
    "hold": lambda page: page.keyboard.down("h"),
    "picker": lambda page: page.locator("details.languages > summary").click(),
}


def loaded(page) -> None:
    """Waits until every picture not folded away is loaded."""
    page.wait_for_function("[...document.images].every((image) => image.complete || !image.checkVisibility())", timeout=20000)


# How tall the page is: the document, or the desk's list, which scrolls
# within the window.
TALL = "Math.max(document.documentElement.scrollHeight, ...[...document.querySelectorAll('.desk .list')].map((list) => list.scrollHeight))"


# How tall the desk's strip of steps is, and the key buttons beside it, which
# are never to make its band taller; hidden, as on a phone, they are 0.
BAND = """(() => { const [steps, keys] = [".desk .steps > .run", ".desk .steps > .by"].map((one) => document.querySelector(one));
    return steps && { steps: steps.offsetHeight, keys: keys.offsetHeight }; })()"""


# The height of a reader's window, and the least a page is pictured at.
WINDOW = 900

# Two frames drawn: in the first the page answers what changed (the desk
# makes its pictures anew when the window's size does), and by the second
# they are drawn.
FRAMES = "new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))"


def resize(page, height: int) -> None:
    """The window made `height` tall, and the page's answer to it drawn, so
    what is asked of the page next is asked of what it now shows."""
    page.set_viewport_size({"width": page.viewport_size["width"], "height": height})
    page.evaluate(FRAMES)


def whole(page) -> None:
    """The window made as tall as the page, every picture on it loaded, lazy
    ones too. A page is never measured shorter than its
    window, so each round measures from a reader's window up, and a picture
    has no height until it loads, so rounds go on until two agree."""
    before = None
    for _ in range(10):
        resize(page, WINDOW)
        height, tall = 0, page.evaluate(TALL)
        while height < tall <= 30000:
            height = tall
            resize(page, height)
            loaded(page)
            tall = page.evaluate(TALL)
        if height == tall == before:
            return
        before = height
    sys.exit(f"pictures: {page.url} has no height of its own: {before} px, then {tall}")


def shoot(browser, url: str, width: int, appearance: str, draft, action, path: Path) -> None:
    """`url` pictured whole at `width`, in `appearance`, every picture on it
    loaded; `draft`, a review being written, kept in the browser first, and
    `action` (`ACTIONS`) done on it."""
    context = browser.new_context(viewport={"width": width, "height": WINDOW}, color_scheme=appearance,
                                  timezone_id="UTC", locale="en-GB")
    if draft is not None:
        key = f"lightbox-draft-{draft['project']}"
        context.add_init_script(f"localStorage.setItem({json.dumps(key)}, {json.dumps(json.dumps(draft))})")
    page = context.new_page()
    # The reader's clock fixed a day past the fixture's last batch, so a
    # page saying how long a picture waited reads the same each run.
    page.clock.set_fixed_time(NOW)
    page.goto(url)
    whole(page)
    if action is not None:
        ACTIONS[action](page)
        # A receipt lies over the window, not the page: pictured as it is in one.
        # One just submitted is of now: its time fixed as every other.
        if page.query_selector("dialog[open]"):
            page.wait_for_load_state("networkidle")
            page.evaluate("""(now) => { for (const time of document.querySelectorAll("time"))
                if (Number(time.dataset.epoch) > now) time.textContent = new Date(now * 1000).toLocaleString(); }""", NOW)
            resize(page, WINDOW)
            loaded(page)
        else:
            whole(page)
    page.evaluate(FRAMES)
    across = page.evaluate("document.documentElement.scrollWidth")
    if across > width:
        sys.exit(f"pictures: {path.parent.name}/{path.name} scrolls sideways: {across} px in a {width} px window")
    band = page.evaluate(BAND)
    if band and band["keys"] > band["steps"]:
        sys.exit(f"pictures: {path.parent.name}/{path.name} has key buttons {band['keys']} px tall beside steps of {band['steps']} px")
    path.parent.mkdir(parents=True, exist_ok=True)
    page.screenshot(path=str(path), animations="disabled", caret="hide")
    context.close()


class Served:
    """`lightbox serve` on loopback with `env`, ended on leaving."""

    def __init__(self, fixture: Fixture, env: dict) -> None:
        self.fixture, self.env = fixture, env

    def __enter__(self):
        Path(self.env["LIGHTBOX_DB"]).parent.mkdir(parents=True, exist_ok=True)
        self.child = subprocess.Popen([str(self.fixture.binary), "serve", "--listen", "127.0.0.1:0"],
                                      env=self.env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        said = json.loads(self.child.stdout.readline())
        self.url = said["serving"]
        return self

    def __exit__(self, *_):
        self.child.terminate()
        self.child.wait()


def web_page(screen: str, appearance: str, round_: int) -> str:
    """An invented web app's page, as fixed HTML: a lighthouse keeper's
    log. In round 2 the front page names a new night, and the archive's
    ground is a shade darker, past no eye's notice (ADR 0020)."""
    nights = ["4 November: fog from the west, the horn sounded until six",
              "3 November: a clear night, two ships north",
              "2 November: lamp cleaned, wick trimmed"]
    if screen == "front":
        rows = (["5 November: gale, a trawler sheltered in the bay"] if round_ == 2 else []) + nights
        body = "<h1>The keeper's log</h1>" + "".join(f"<p class=row>{row}</p>" for row in rows)
    elif screen == "archive":
        body = "<h1>Archive</h1>" + "".join(f"<p class=row>{year}: twelve months</p>" for year in (2026, 2025, 2024))
    else:
        body = f"<h1>{nights[0].split(':')[0]}</h1><p>{nights[0].split(': ')[1]}.</p>"
    ground = "#f6f3ec" if screen == "archive" and round_ == 2 else "#f7f4ed"
    ink, bar, rule = "#2a2620", "#2a2620", "#d8d1c2"
    if appearance == "dark":
        ground, ink, bar, rule = "#1d1a16" if ground == "#f7f4ed" else "#1e1b17", "#ece5d8", "#3a342b", "#4a4338"
    return f"""<!doctype html><html><head><meta charset=utf-8><style>
body {{ margin:0; font: 17px/1.5 Georgia, serif; background:{ground}; color:{ink}; }}
nav {{ padding: 18px 48px; background:{bar}; color:#f7f4ed; font: 600 15px system-ui, sans-serif; }}
main {{ max-width: 760px; margin: 48px auto; padding: 0 16px; }}
h1 {{ font-size: 40px; margin: 0 0 24px; }}
.row {{ padding: 14px 0; border-bottom: 1px solid {rule}; margin: 0; }}
</style></head><body><nav>Lantern · Log · Archive · Search</nav><main>{body}</main></body></html>"""


def chart_page(screen: str, state: str, round_: int) -> str:
    """An invented chart app's page, as fixed HTML; round 2 says one line
    more."""
    name, of = (words.replace("-", " ").capitalize() for words in (state, screen))
    rows = ["North channel", "South channel"]
    more = ["Sent to the second mate" if state == "chart-sent" else "12 m at low water"] if round_ == 2 else []
    return f"""<!doctype html><html><head><meta charset=utf-8><style>
body {{ margin:0; font: 18px/1.5 system-ui, sans-serif; background:#eef3f1; color:#16302b; }}
main {{ max-width: 760px; margin: 72px auto; }}
h1 {{ font-size: 40px; margin: 0 0 24px; }}
p {{ margin: 0 0 12px; padding: 16px; background:#fff; border-radius: 8px; }}
</style></head><body><main><small>{of}</small><h1>{name}</h1>{"".join(f"<p>{row}</p>" for row in more + rows)}</main></body></html>"""


def app_screen(screen: str, state: str, language: str, appearance: str, round_: int) -> str:
    """An invented tide app's screen, as fixed HTML: what a render test of
    some app would picture, for the pages to show."""
    ja = language == "ja"
    words = {
        "home": ("ホーム" if ja else "Harbor", "次の満潮" if ja else "Next high water"),
        "tides": ("潮汐" if ja else "Tides", "今日" if ja else "Today"),
        "settings": ("設定" if ja else "Settings", "通知" if ja else "Alerts"),
    }[screen]
    dark = appearance == "dark"
    ground, ink, card, accent = ("#0e2233", "#e6eef5", "#17344d", "#5ec2c6") if dark else ("#f2f6f9", "#0e2233", "#ffffff", "#137a83")
    if state == "start":
        body = f"<div class=hero>{'港へようこそ' if ja else 'Welcome aboard'}</div><button>{'サインイン' if ja else 'Sign in'}</button>"
    elif state == "empty":
        body = f"<p class=quiet>{'潮汐データがありません' if ja else 'No tides for this harbour yet'}</p>"
    elif screen == "settings":
        body = "".join(f"<div class=row>{name}<span>{'ON' if n == 0 or (n, round_) == (1, 3) else ''}</span></div>"
                       for n, name in enumerate(["Low water", "High water", "Storm"]))
    else:
        rows = ["06:12  4.1 m", "12:30  0.8 m", "18:41  4.3 m", "00:55  0.6 m"][: 2 + round_]
        name = "Port Isaac" if round_ < 3 else "Isaac"
        header = f"<div class=card><b>{name}</b><br>{words[1]} 18:41</div>" if screen == "home" else ""
        gap = "<div style='height:%dpx'></div>" % (120 if round_ == 2 else 24)
        body = header + gap + "".join(f"<div class=row>{row}</div>" for row in rows)
    return f"""<!doctype html><html><head><meta charset=utf-8><style>
body {{ margin:0; font: 15px/1.4 -apple-system, sans-serif; background:{ground}; color:{ink}; }}
header {{ padding: 18px 16px 10px; font-weight: 700; font-size: 22px; }}
.card {{ margin: 0 16px; padding: 16px; border-radius: 14px; background:{card}; }}
.row {{ margin: 8px 16px; padding: 12px 14px; border-radius: 10px; background:{card}; display:flex; justify-content:space-between; }}
.hero {{ margin: 120px 16px 24px; font-size: 28px; font-weight: 700; color:{accent}; }}
button {{ margin: 0 16px; width: calc(100% - 32px); padding: 12px; border: 0; border-radius: 10px; background:{accent}; color:{ground}; font: inherit; }}
.quiet {{ margin: 160px 16px; text-align: center; opacity: .6; }}
</style></head><body><header>{words[0]}</header>{body}</body></html>"""


if __name__ == "__main__":
    main()
