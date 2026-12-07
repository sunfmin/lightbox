# /// script
# requires-python = ">=3.12"
# dependencies = ["playwright==1.65.3"]
# ///
"""A submitted review's receipt, tested in the page picture run's browser:
the overlay that shows, after a submit, the issue filed and everything the
agent will read.

    uv run pictures/receipt.py [--binary target/debug/lightbox]

It adds two versions of one tall picture to a store of its own, whose issues
a stand-in `factorium` files, and checks:

- two comments and a summary submitted open the overlay with the issue's id
  and title as they were filed, both comments' words and crops, the summary
  and, folded, the issue's body; every comment is still unread;
- Escape, the button and a click outside each close it, the page not
  reloaded and where it was scrolled; a text selection let go outside does
  not;
- it opens again from the review listed on the batch's page, with each
  comment's state and the agent's note;
- a submit spanning two batches shows both issues; when one of the two is
  refused, which was sent and which was not, the unsent still in the panel;
- an undelivered review shows its reason, and is delivered again from there;
- one a `lightbox review` waits on says the agent has it.

It prints one JSON object and exits 1 on the first check that fails. Like
pictures.py it is not in `./gate.sh`: a browser is too slow for the fast
gate.
"""

import json
import re

from annotate import run, tall
from pictures import Fixture, Served, loaded

OVERLAY = "dialog.receipts"


def check(fixture: Fixture) -> list:
    image, project, (first, second) = tall(fixture, "receipt test")
    fixture.tracker([{"name": "tall", "path": str(fixture.scratch / "tall"), "base": "main"}])
    failing = fixture.scratch / "fail"
    checked = []

    def table(name: str) -> list:
        return fixture.run(["db", "export"])["tables"][name]

    with Served(fixture, fixture.env) as served:
        context = fixture.browser.new_context(viewport={"width": 1440, "height": 640})
        page = context.new_page()
        overlay = page.locator(OVERLAY)

        def load(path: str) -> None:
            page.goto(f"{served.url}{path}")
            loaded(page)
            page.evaluate("window.stayed = true")

        def comment(text: str, down: float, across: float = 0) -> None:
            """A comment on the picture, `down` it: a region `across` wide, or a point."""
            box = page.locator(".annotate img").bounding_box()
            x, y = box["x"] + box["width"] * 0.2, box["y"] + box["height"] * down
            page.mouse.move(x, y)
            page.mouse.down()
            if across:
                page.mouse.move(x + box["width"] * across, y + 40, steps=4)
            page.mouse.up()
            page.keyboard.type(text)
            page.keyboard.press("Enter")

        def submit(summary: str) -> None:
            page.locator("aside#review textarea[name=summary]").fill(summary)
            page.locator("aside#review button.submit").click()
            page.wait_for_selector(f"{OVERLAY}[open]")

        def closed(how: str, scrolled: float) -> None:
            assert not overlay.is_visible(), f"{how} does not close the overlay"
            assert page.evaluate("scrollY") == scrolled, f"{how} moved the page to {page.evaluate('scrollY')}, not {scrolled}"
            assert page.evaluate("window.stayed === true"), f"{how} reloaded the page"

        # Two comments and a summary, submitted from a page scrolled down.
        load(f"/images/{image}/versions/2")
        page.evaluate("scrollTo(0, 120)")
        comment("The tide times are too small", 0.2, across=0.5)
        comment("Is this <low> water?", 0.3)
        scrolled = page.evaluate("scrollY")
        assert scrolled > 0, "the page is not scrolled"
        submit("Larger times, please.")
        (filed,) = fixture.filed.iterdir()
        title, body = filed.read_text().split("\n", 1)
        said = overlay.inner_text()
        for part in (f"tall#{filed.name}", title, "The tide times are too small", "Is this <low> water?",
                     "Larger times, please.", "screens/tides.png v2"):
            assert part in said, f"the overlay lacks {part!r}: {said}"
        loaded(page)
        crops = page.evaluate(f"""[...document.querySelectorAll('{OVERLAY} .record .crop')].map((crop) => {{
            const inside = (outer, inner) => inner.left >= outer.left - 9 && inner.right <= outer.right + 9
                && inner.top >= outer.top - 9 && inner.bottom <= outer.bottom + 9;
            const mark = crop.querySelector('.crop-mark');
            return crop.querySelector('img').naturalWidth > 0
                && inside(crop.getBoundingClientRect(), mark.getBoundingClientRect()) && mark.classList[1]; }})""")
        assert crops == ["region", "point"], f"the crops, each with its mark: {crops}"
        assert not overlay.locator(".filed").is_visible(), "the issue's body is not folded"
        overlay.locator("details > summary").click()
        assert overlay.locator(".filed").inner_text().strip() == body.strip(), "the body is not the one filed"
        states = [row["state"] for row in table("comments")]
        assert states == ["unread", "unread"], f"the receipt marked the comments {states}"
        checked.append(f"two comments and a summary: tall#{filed.name} with its title, both crops, the body folded, both unread")

        page.keyboard.press("Escape")
        closed("Escape", scrolled)
        listed = page.locator("#reviews a.open-receipt")
        assert listed.count() == 1, "the review is not listed on the page without a reload"

        # Opened again from the batch's page, the agent at work since.
        done, _ = table("comments")
        (review,) = [row["id"] for row in table("reviews")]
        fixture.run(["feedback", str(review)])
        fixture.run(["done", str(done["id"]), "--note", "Set at 17 pt"])
        load(f"/batches/{second}")
        listed.scroll_into_view_if_needed()
        scrolled = page.evaluate("scrollY")

        def reopen() -> None:
            listed.click()
            page.wait_for_selector(f"{OVERLAY}[open]")

        reopen()
        records = overlay.locator(".record").all_inner_texts()
        assert "done" in records[0] and "Set at 17 pt" in records[0], records
        assert re.search(r"\bread\b", records[1]), records
        overlay.locator("button.close").click()
        closed("its button", scrolled)
        reopen()
        words = overlay.locator(".record .words").first.bounding_box()
        page.mouse.move(words["x"] + 2, words["y"] + 5)
        page.mouse.down()
        page.mouse.move(5, 300, steps=4)
        page.mouse.up()
        assert overlay.is_visible(), "a selection let go outside closes the overlay"
        page.mouse.wheel(0, -200)
        page.mouse.click(5, 300)
        closed("a click outside", scrolled)
        checked.append("opened again from the batch's page, each comment's state and the note; closed three ways, the page kept")

        # One submit of two batches: two issues.
        def two(summary: str) -> None:
            for version, text in ((1, "On the first"), (2, "On the second")):
                load(f"/images/{image}/versions/{version}")
                comment(text, 0.1)
            submit(summary)

        two("Both, please.")
        said = overlay.inner_text()
        for part in ("tall#42", "tall#43", "On the first", "On the second"):
            assert part in said, f"the overlay of two batches lacks {part!r}: {said}"
        checked.append("a submit of two batches shows tall#42 and tall#43")

        # The first of two refused: the other is sent, and it stays.
        def refuse(route) -> None:
            if route.request.post_data_json["review"]["batch"] == first:
                route.fulfill(status=500, content_type="application/json", body='{"error": "the store is locked"}')
            else:
                route.continue_()

        page.route("**/api/submit", refuse)
        two("Once more.")
        unsent = overlay.locator("article.unsent").inner_text()
        assert "Not sent" in unsent and f"batch #{first}" in unsent and "the store is locked" in unsent, unsent
        assert "tall#44" in overlay.locator("article.delivered").inner_text(), overlay.inner_text()
        page.keyboard.press("Escape")
        left = page.locator("aside#review .record .words").all_inner_texts()
        assert left == ["On the first"], f"the panel keeps {left}"
        assert page.locator("aside#review textarea[name=summary]").input_value() == "Once more.", "the summary left with it"
        page.unroute("**/api/submit")
        checked.append("one of two refused: the overlay says which, and it stays in the panel with the summary")

        # The tracker down: why, and delivered again from the overlay.
        failing.touch()
        submit("Once more.")
        said = overlay.locator("article.undelivered").inner_text()
        assert said.startswith("Not delivered") and "the daemon is not running" in said, said
        colour = page.evaluate(f"getComputedStyle(document.querySelector('{OVERLAY} .undelivered.badge')).color")
        amber = page.evaluate("""(() => { const probe = document.body.appendChild(document.createElement('i'));
            probe.style.color = 'var(--caution)'; const { color } = getComputedStyle(probe); probe.remove(); return color; })()""")
        assert colour == amber, f"said in {colour}, not the amber {amber}"
        again = overlay.locator("button.deliver")
        again.click()
        page.wait_for_function(f"document.querySelector('{OVERLAY} output.delivering')?.textContent === 'Still not delivered.'")
        failing.unlink()
        again.click()
        page.wait_for_selector(f"{OVERLAY} article.delivered")
        assert "tall#45" in overlay.inner_text(), overlay.inner_text()
        page.keyboard.press("Escape")
        assert page.locator("#reviews button.deliver").count() == 0, "the list still offers to deliver it"
        assert page.evaluate("window.stayed === true"), "delivering again reloaded the page"
        checked.append("undelivered: the reason in the amber, delivered again from the overlay as tall#45")

        # A batch an agent waits on: it has the review, no issue.
        fixture.await_review(second)
        load(f"/images/{image}/versions/2")
        comment("For the one waiting", 0.1)
        submit("")
        said = overlay.inner_text()
        assert "The agent has it" in said and "tall#" not in said, said
        assert len(list(fixture.filed.iterdir())) == 5, "it was filed as an issue"
        checked.append("a review an agent waits on says the agent has it")
        context.close()
    return checked


if __name__ == "__main__":
    run("receipt", __doc__, check)
