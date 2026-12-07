# /// script
# requires-python = ">=3.12"
# dependencies = ["playwright==1.65.3"]
# ///
"""The comparison page's drawing and commenting, tested in the page picture
run's browser: a box dragged across a 1206×2622 picture, released outside it,
its comment written in the page's own box.

    uv run pictures/annotate.py [--binary target/debug/lightbox]

It adds two versions of one tall picture to a store of its own, serves it,
and on the second version's comparison page, in a 1920 px window, the review panel beside it, checks:

- the picture is shown at its column's width, taller than the 720 px it was
  once capped at;
- a drag draws a live box in the pencil while it moves, and releasing it
  outside the picture still ends it;
- the comment box opens focused beside it, and typing and Enter keep a region
  comment of the right geometry in the image's own pixels;
- a click opens the box for a point, and Escape discards it;
- the browser's `prompt` is never called (it is stubbed to fail the test).

It prints one JSON object and exits 1 on the first check that fails. Like
pictures.py it is not in `./gate.sh`: a browser is too slow for the fast gate.
"""

import argparse
import json
import shutil
import sys
import tempfile
from pathlib import Path

from playwright.sync_api import sync_playwright

from pictures import Fixture, Served

WIDTH, HEIGHT = 1206, 2622


def run(name: str, doc: str, check) -> None:
    """The browser test `name`, `doc` its docstring: `check` on a fixture of
    its own, what it checked printed as one JSON object, exiting 1 on the
    first that fails."""
    parser = argparse.ArgumentParser(description=doc.split("\n\n")[0])
    parser.add_argument("--binary", default="target/debug/lightbox")
    args = parser.parse_args()
    binary = Path(args.binary).resolve()
    if not binary.is_file():
        sys.exit(f"{name}: no binary at {binary}: cargo build -p lightbox --features local,serve,remote")
    scratch = Path(tempfile.mkdtemp(prefix=f"lightbox-{name}-")).resolve()
    try:
        with sync_playwright() as playwright:
            browser = playwright.chromium.launch()
            try:
                checked = check(Fixture(scratch, binary, browser))
            finally:
                browser.close()
    except AssertionError as failed:
        print(json.dumps({"ok": False, "failed": str(failed)}))
        sys.exit(1)
    finally:
        shutil.rmtree(scratch, ignore_errors=True)
    print(json.dumps({"ok": True, "checked": checked}))


def tall(fixture: Fixture, submitter: str) -> tuple:
    """Two versions of one tall picture added, each in a batch of its own:
    the image, its project and the two batches."""
    repo = fixture.repo("tall", "https://example.test/fixtures/tall")
    picture = repo / "screens" / "tides.png"
    batches = []
    for round_ in (1, 2):
        fixture.screen(picture, "tides", "list", "en", "light", round_)
        batches.append(fixture.run(["add", "--submitter", submitter, str(picture.parent)], cwd=repo)["batch"])
    (image,) = fixture.images().values()
    (project,) = fixture.project_ids().values()
    return image, project, batches


def check(fixture: Fixture) -> list:
    image, project, _ = tall(fixture, "annotate test")
    draft = f"lightbox-draft-{project}"
    checked = []
    with Served(fixture, fixture.env) as served:
        context = fixture.browser.new_context(viewport={"width": 1920, "height": 1080})
        context.add_init_script("window.prompt = () => { window.prompted = true; throw new Error('prompt'); };")
        page = context.new_page()
        page.goto(f"{served.url}/images/{image}/versions/2")
        page.wait_for_function("[...document.images].every((image) => image.complete && image.naturalWidth)")
        shown = page.locator(".annotate img")
        box = shown.bounding_box()
        column = page.evaluate("document.querySelector('.annotate').closest('figure').clientWidth")
        assert abs(box["width"] - column) < 1, f"the picture is {box['width']} px wide in a {column} px column"
        assert box["height"] > 720, f"the picture is shown {box['height']} px tall"
        assert abs(box["height"] / box["width"] - HEIGHT / WIDTH) < 0.01, f"the picture is out of shape: {box}"
        checked.append(f"shown {box['width']:.0f}×{box['height']:.0f} in a {column} px column")

        def at(x: float, y: float) -> list:
            """The image pixel under the screen point (x, y), held to the picture."""
            column = min(max(int((x - box["x"]) / box["width"] * WIDTH), 0), WIDTH - 1)
            row = min(max(int((y - box["y"]) / box["height"] * HEIGHT), 0), HEIGHT - 1)
            return [column, row]

        start = (box["x"] + box["width"] * 0.2, box["y"] + box["height"] * 0.3)
        middle = (box["x"] + box["width"] * 0.5, box["y"] + box["height"] * 0.4)
        end = (box["x"] + box["width"] + 120, box["y"] + box["height"] * 0.55)
        page.mouse.move(*start)
        page.mouse.down()
        page.mouse.move(*middle, steps=6)
        live = page.locator(".mark.live.region")
        assert live.count() == 1, "no box is drawn while dragging"
        drawn = live.bounding_box()
        assert drawn["width"] > 50 and drawn["height"] > 50, f"the box drawn is {drawn}"
        border = page.evaluate("getComputedStyle(document.querySelector('.mark.live')).borderTopColor")
        pencil = page.evaluate("getComputedStyle(document.documentElement).getPropertyValue('--pencil').trim()")
        assert border == rgb(pencil), f"the box is drawn in {border}, not the pencil {pencil}"
        checked.append(f"a box {drawn['width']:.0f}×{drawn['height']:.0f} drawn while dragging, in the pencil")
        page.mouse.move(*end, steps=6)
        page.mouse.up()
        (x0, y0), (x1, y1) = at(*start), at(*end)
        expected = {"shape": "region", "x": min(x0, x1), "y": min(y0, y1),
                    "width": abs(x1 - x0) + 1, "height": abs(y1 - y0) + 1}
        assert x1 == WIDTH - 1, "the release was not outside the picture"
        assert page.evaluate("document.activeElement.matches('.composer textarea')"), "the comment box is not focused"
        page.keyboard.type("The tide times are too small")
        page.keyboard.press("Enter")
        comments = page.evaluate(
            f"JSON.parse(localStorage.getItem('{draft}')).images['{image}:2'].comments")
        assert comments == [{"geometry": expected, "text": "The tide times are too small"}], \
            f"kept {comments}, expected {expected}"
        assert page.locator(".composer").count() == 0, "the comment box stayed open after Enter"
        assert page.locator(".mark.drafted.region").count() == 1, "the saved comment has no mark"
        checked.append(f"released outside, kept {expected}")

        point = (box["x"] + box["width"] * 0.6, box["y"] + box["height"] * 0.2)
        page.mouse.click(*point)
        assert page.locator(".mark.live.point").count() == 1, "a click marks no point"
        assert page.evaluate("document.activeElement.matches('.composer textarea')"), "no comment box for the point"
        page.keyboard.press("Escape")
        assert page.locator(".composer, .mark.live").count() == 0, "Escape left the comment box"
        kept = page.evaluate(
            f"JSON.parse(localStorage.getItem('{draft}')).images['{image}:2'].comments.length")
        assert kept == 1, f"Escape kept a comment: {kept}"
        checked.append("a click opens a point's box; Escape discards it")

        assert not page.evaluate("window.prompted === true"), "the browser's prompt was called"
        checked.append("prompt never called")
        context.close()
    return checked


def rgb(hex_colour: str) -> str:
    """`#rrggbb` as the browser computes it."""
    red, green, blue = (int(hex_colour[at:at + 2], 16) for at in (1, 3, 5))
    return f"rgb({red}, {green}, {blue})"


if __name__ == "__main__":
    run("annotate", __doc__, check)
