# /// script
# requires-python = ">=3.12"
# dependencies = ["playwright==1.65.3"]
# ///
"""The review panel, tested in the page picture run's browser: a comment
saved on a tall picture lands in the panel in view, one draft per project
whatever page it was written on, drafts under the old keys moved into it,
and no browser dialog.

    uv run pictures/panel.py [--binary target/debug/lightbox]

It adds two versions of one tall picture to a store of its own, serves it,
and checks, in a window 1440 px wide and 640 tall unless it says:

- on the second version's comparison page, opened without `?batch=`, a box
  drawn and its comment saved appears as a record in the panel in view, no
  scroll, marked in the pencil, the submit button in view and counting it;
- the same record shows in the panel of the batch that made the version and
  of the project's inbox; a record is edited in place there, and removing
  one removes its mark;
- the first page and the project list name the project's unsent count;
- submitted from the inbox, it is one review of that batch, and the count
  leaves the first page;
- drafts under the three old keys appear in the panel after a load, the
  old keys gone;
- at 390 px the panel is a bar at the window's foot, its submit button in
  view, its count opening it as a sheet;
- no `prompt`, `confirm`, `alert` or `beforeunload` is ever used.

It prints one JSON object and exits 1 on the first check that fails. Like
pictures.py it is not in `./gate.sh`: a browser is too slow for the fast
gate.
"""

import argparse
import json
import shutil
import sys
import tempfile
from pathlib import Path

from playwright.sync_api import sync_playwright

from annotate import tall
from pictures import Fixture, Served, drag

# Every dialog a page could open, and leaving's, each recorded if used.
DIALOGS = """
for (const name of ["prompt", "confirm", "alert"])
  window[name] = () => { window.dialogs = [...(window.dialogs ?? []), name]; };
const listen = EventTarget.prototype.addEventListener;
EventTarget.prototype.addEventListener = function (type, ...rest) {
  if (type === "beforeunload") window.dialogs = [...(window.dialogs ?? []), type];
  return listen.call(this, type, ...rest);
};
"""


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--binary", default="target/debug/lightbox")
    args = parser.parse_args()
    binary = Path(args.binary).resolve()
    if not binary.is_file():
        sys.exit(f"panel: no binary at {binary}: cargo build -p lightbox --features local,serve,remote")
    scratch = Path(tempfile.mkdtemp(prefix="lightbox-panel-")).resolve()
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


def in_view(page, selector: str) -> bool:
    """Whether the first element `selector` finds lies wholly in the window."""
    return page.evaluate(
        """(selector) => { const box = document.querySelector(selector).getBoundingClientRect();
        return box.width > 0 && box.top >= 0 && box.left >= 0 && box.bottom <= innerHeight && box.right <= innerWidth; }""",
        selector)


def check(fixture: Fixture) -> list:
    image, project, (first, second) = tall(fixture, "panel test")
    draft_key = f"lightbox-draft-{project}"
    checked = []
    with Served(fixture, fixture.env) as served:
        context = fixture.browser.new_context(viewport={"width": 1440, "height": 640})
        context.add_init_script(DIALOGS)
        page = context.new_page()

        def drafted() -> dict:
            return page.evaluate(f"JSON.parse(localStorage.getItem('{draft_key}'))")

        def load(path: str) -> None:
            page.goto(f"{served.url}{path}")
            page.wait_for_function("[...document.images].every((image) => image.complete || !image.checkVisibility())")

        # A box saved on the comparison opened without ?batch=.
        load(f"/images/{image}/versions/2")
        box = page.locator(".annotate img").bounding_box()
        assert box["height"] > 640, f"the picture is not taller than the window: {box}"
        scrolled = page.evaluate("scrollY")
        drag(page, finish=True, save=True, comment="The tide times are too small")
        record = "aside#review .record[data-record^=comment]"
        assert page.locator(record).count() == 1, "the saved comment is no record in the panel"
        assert page.evaluate("scrollY") == scrolled, "the page scrolled"
        assert in_view(page, record), "the record is out of view"
        assert in_view(page, "aside#review button.submit"), "the submit button is out of view"
        assert page.locator(f"{record}.fresh").count() == 1, "the new record is not marked"
        fresh = page.evaluate(f"getComputedStyle(document.querySelector('{record}')).borderTopColor")
        pencil = page.evaluate("getComputedStyle(document.documentElement).getPropertyValue('--pencil').trim()")
        assert fresh == rgb(pencil), f"the new record is marked in {fresh}, not the pencil"
        submit = page.locator("aside#review button.submit").inner_text()
        assert submit == "Submit 1 comment", f"the button says {submit!r}"
        unsent = page.locator("aside#review button.unsent").inner_text()
        assert unsent == "1 comment, not sent yet", f"the panel says {unsent!r}"
        crop = page.locator(f"{record} .crop").bounding_box()
        mark = page.locator(f"{record} .crop-mark").bounding_box()
        inside = crop["x"] <= mark["x"] and mark["x"] + mark["width"] <= crop["x"] + crop["width"] + 1 \
            and crop["y"] <= mark["y"] and mark["y"] + mark["height"] <= crop["y"] + crop["height"] + 1
        assert inside, f"the record's crop {crop} does not hold its mark {mark}"
        kept = drafted()["images"][f"{image}:2"]
        assert kept["batch"] == second, f"kept in batch {kept['batch']}, not the version's {second}"
        checked.append(f"saved on a {box['height']:.0f} px picture: a record in view, no scroll, the button saying {submit!r}")

        # The same draft on the batch's page and the project's inbox.
        load(f"/batches/{second}")
        assert page.locator(record).count() == 1, "the batch's panel lacks the comment"
        load(f"/projects/{project}/inbox")
        assert page.locator(record).count() == 1, "the inbox's panel lacks the comment"
        assert page.locator(".mark.drafted").count() == 1, "the inbox's picture lacks the mark"
        checked.append("the comment shows on the batch's page and the inbox")

        # A second comment, a point, removed by its record: its mark goes.
        area = page.locator(".annotate img").bounding_box()
        page.mouse.click(area["x"] + area["width"] * 0.5, area["y"] + area["height"] * 0.1)
        page.keyboard.type("Remove me")
        page.keyboard.press("Enter")
        assert page.locator(".mark.drafted").count() == 2, "the point has no mark"
        page.locator(f"{record}[data-record$=' 2'] button", has_text="Remove").click()
        assert page.locator(".mark.drafted").count() == 1, "removing the record left its mark"
        assert len(drafted()["images"][f"{image}:2"]["comments"]) == 1, "removing the record left the comment"
        checked.append("removing a record removes its mark")

        # A record's words edited in place.
        page.locator(f"{record} button", has_text="Edit").click()
        page.keyboard.press("ControlOrMeta+a")
        page.keyboard.type("The tide times are far too small")
        page.keyboard.press("Enter")
        edited = drafted()["images"][f"{image}:2"]["comments"][0]["text"]
        assert edited == "The tide times are far too small", f"the edit kept {edited!r}"
        assert page.locator(f"{record} .words").inner_text() == edited, "the record shows the old words"
        checked.append("a record's words edited in place")

        # Choosing a record goes to its mark.
        page.evaluate("scrollTo(0, 0)")
        page.locator(f"{record} button.go").click()
        assert page.evaluate("document.activeElement.closest('.mark.drafted') !== null"), "the record's mark is not aimed at"
        checked.append("choosing a record focuses its mark")

        # The first page and the project list count it.
        for path in ("/", "/projects"):
            load(path)
            said = page.locator("#unsent").inner_text()
            assert "1 comment, not sent yet" in said and "example.test/fixtures/tall" in said, f"{path} says {said!r}"
            href = page.locator("#unsent a").get_attribute("href")
            assert href == f"/projects/{project}/inbox", f"{path} links to {href}"
        checked.append("the first page and the project list say 1 comment, not sent yet")

        # Submitted from the inbox: one review of the version's batch.
        load(f"/projects/{project}/inbox")
        page.locator("aside#review textarea[name=summary]").fill("Larger times, please.")
        page.locator("aside#review button.submit").click()
        page.wait_for_function("document.querySelector('aside#review output.said').textContent.startsWith('Submitted')")
        reviews = [row for row in fixture.run(["db", "export"])["tables"]["reviews"] if row["submitted_at"]]
        assert [(row["batch"], row["summary"]) for row in reviews] == [(second, "Larger times, please.")], reviews
        comments = fixture.run(["db", "export"])["tables"]["comments"]
        assert [row["text"] for row in comments] == ["The tide times are far too small"], comments
        assert drafted() is None, f"the draft stayed: {drafted()}"
        load("/")
        assert page.locator("#unsent").inner_text() == "", "the first page still counts it"
        checked.append(f"submitted from the inbox as one review of batch {second}; the count is gone")

        assert page.evaluate("window.dialogs ?? []") == [], page.evaluate("window.dialogs")
        context.close()

        # Drafts under the three old keys, moved into the project's one.
        old = {
            "lightbox-review-own": {"batch": None, "summary": "Mostly fine", "images": {f"{image}:1": {
                "image": image, "version": 1, "verdict": "needs_change", "comments": [
                    {"geometry": {"shape": "point", "x": 10, "y": 20}, "text": "own"}]}}},
            f"lightbox-review-{first}": {"batch": first, "summary": "", "images": {f"{image}:2": {
                "image": image, "version": 2, "verdict": None, "comments": [
                    {"geometry": {"shape": "point", "x": 30, "y": 40}, "text": "batch"}]}}},
            f"lightbox-review-inbox-{project}": {"batch": None, "summary": "", "texts": {}, "images": {f"{image}:2": {
                "image": image, "version": 2, "verdict": "pass", "batch": second, "comments": [
                    {"geometry": {"shape": "region", "x": 0, "y": 0, "width": 50, "height": 50}, "text": "inbox"}]}}},
        }
        context = fixture.browser.new_context(viewport={"width": 1440, "height": 900})
        context.add_init_script(DIALOGS + "if (!sessionStorage.getItem('seeded')) { sessionStorage.setItem('seeded', '1'); "
                                + "".join(f"localStorage.setItem({json.dumps(key)}, {json.dumps(json.dumps(value))});"
                                          for key, value in old.items()) + "}")
        page = context.new_page()
        load(f"/batches/{second}")
        page.wait_for_selector(record)
        texts = sorted(page.locator(f"{record} .words").all_inner_texts())
        assert texts == ["batch", "inbox", "own"], f"the panel shows {texts}"
        keys = page.evaluate("Object.keys(localStorage).filter((key) => key.startsWith('lightbox-review-'))")
        assert keys == [], f"the old keys stay: {keys}"
        moved = drafted()
        assert moved["summary"] == "Mostly fine", moved
        assert moved["images"][f"{image}:1"]["batch"] == first, moved
        checked.append("drafts under the three old keys appear after a load, the keys gone")

        # A narrow window: a bar at the foot, its count opening the sheet.
        page.set_viewport_size({"width": 390, "height": 844})
        assert in_view(page, "aside#review button.submit"), "the bar's submit button is out of view"
        assert not page.locator("aside#review .records").is_visible(), "the bar shows the records"
        page.locator("aside#review button.unsent").click()
        assert page.locator("aside#review .records").is_visible(), "the count opens no sheet"
        assert in_view(page, "aside#review button.submit"), "the sheet's submit button is out of view"
        checked.append("narrow: a bar with its submit button, its count opening the sheet")
        assert page.evaluate("window.dialogs ?? []") == [], page.evaluate("window.dialogs")
        checked.append("no prompt, confirm, alert or beforeunload")
        context.close()
    return checked


def rgb(hex_colour: str) -> str:
    """`#rrggbb` as the browser computes it."""
    red, green, blue = (int(hex_colour[at:at + 2], 16) for at in (1, 3, 5))
    return f"rgb({red}, {green}, {blue})"


if __name__ == "__main__":
    main()
