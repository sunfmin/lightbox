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
  reloaded and the picture where it was scrolled; a text selection let go
  outside does not;
- what is sent while that issue is open joins it: a submit spanning two
  batches shows it twice, and files none; when one of the two is refused, which was sent and which was not, the unsent still in the column;
- an undelivered review shows its reason, opens again from the desk's list,
  and is delivered again from there;
- one a `lightbox review` waits on says the agent has it.

It prints one JSON object and exits 1 on the first check that fails. Like
pictures.py it is not in `./gate.sh`: a browser is too slow for the fast
gate.
"""

from annotate import colour, run, tall
from panel import SCROLLED
from pictures import Fixture, Served, loaded, receipt, submit, summarize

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
            """A comment on the picture, `down` its view: a region `across` wide, or a point."""
            box = page.locator(".annotate img").bounding_box()
            view = page.locator(".work .stage").bounding_box()
            x, y = box["x"] + box["width"] * 0.2, view["y"] + view["height"] * down
            page.mouse.move(x, y)
            page.mouse.down()
            if across:
                page.mouse.move(x + box["width"] * across, y + 40, steps=4)
            page.mouse.up()
            page.keyboard.type(text)
            page.keyboard.press("Enter")

        def send(summary: str) -> None:
            if summary:
                summarize(page, summary)
            submit(page)

        def closed(how: str, scrolled: float) -> None:
            assert not overlay.is_visible(), f"{how} does not close the overlay"
            now = page.evaluate(SCROLLED)
            assert now == scrolled, f"{how} moved the picture to {now}, not {scrolled}"
            assert page.evaluate("window.stayed === true"), f"{how} reloaded the page"

        # Two comments and a summary, submitted with the picture scrolled down.
        load(f"/?batch={second}")
        page.evaluate("document.querySelector('.work .stage').scrollTop = 120")
        comment("The tide times are too small", 0.2, across=0.5)
        comment("Is this <low> water?", 0.5)
        assert page.evaluate(SCROLLED) > 0, "the picture is not scrolled"
        send("Larger times, please.")
        (filed,) = fixture.filed.iterdir()
        title, body = filed.read_text().split("\n", 1)
        said = overlay.inner_text()
        for part in (f"tall#{filed.name}", title, "The tide times are too small", "Is this <low> water?",
                     "Larger times, please.", "tides.png v2", "screens/tides.png"):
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

        # Closed three ways, sent anew each time; the column gone, the picture
        # has another width, so what is kept is where it is while this is open.
        scrolled = page.evaluate(SCROLLED)
        words = overlay.locator(".record .words").first.bounding_box()
        page.mouse.move(words["x"] + 2, words["y"] + 5)
        page.mouse.down()
        page.mouse.move(5, 300, steps=4)
        page.mouse.up()
        assert overlay.is_visible(), "a selection let go outside closes the overlay"
        page.mouse.click(5, 300)
        closed("a click outside", scrolled)
        for how, close in (("Escape", lambda: page.keyboard.press("Escape")),
                           ("its button", lambda: overlay.get_by_role("button", name="Close").click())):
            comment(f"Closed by {how}", 0.7)
            send("")
            scrolled = page.evaluate(SCROLLED)
            close()
            closed(how, scrolled)
        checked.append("closed three ways, the page kept")

        # One submit of two batches: both join the issue open.
        def two(summary: str) -> None:
            for batch, text in ((first, "On the first"), (second, "On the second")):
                load(f"/?batch={batch}")
                comment(text, 0.3)
            send(summary)

        two("Both, please.")
        said = overlay.inner_text()
        for part in ("On the first", "On the second"):
            assert part in said, f"the overlay of two batches lacks {part!r}: {said}"
        joined = overlay.locator("article.delivered h3").all_inner_texts()
        assert joined == ["tall#41 being worked on"] * 2, f"the overlay of two batches says {joined}"
        checked.append("a submit of two batches joins both to tall#41")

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
        assert "tall#41" in overlay.locator("article.delivered").inner_text(), overlay.inner_text()
        page.keyboard.press("Escape")
        left = page.locator("aside#review .record .words").all_inner_texts()
        assert left == ["On the first"], f"the column keeps {left}"
        assert page.locator("aside#review textarea[name=summary]").input_value() == "Once more.", "the summary left with it"
        page.unroute("**/api/submit")
        checked.append("one of two refused: the overlay says which, and it stays in the column with the summary")

        # The tracker down: why, and delivered again from the overlay.
        failing.touch()
        send("Once more.")
        said = overlay.locator("article.undelivered").inner_text()
        assert said.startswith("Not delivered") and "the daemon is not running" in said, said
        said_in = page.evaluate(f"getComputedStyle(document.querySelector('{OVERLAY} .undelivered.badge')).color")
        amber = colour(page, "caution")
        assert said_in == amber, f"said in {said_in}, not the amber {amber}"
        page.keyboard.press("Escape")
        load(f"/?project={project}")
        receipt(page)
        again = overlay.locator("button.deliver")
        again.click()
        page.wait_for_function(f"document.querySelector('{OVERLAY} output.delivering')?.textContent === 'Still not delivered.'")
        failing.unlink()
        again.click()
        page.wait_for_selector(f"{OVERLAY} article.delivered")
        assert "tall#41 being worked on" in overlay.inner_text(), overlay.inner_text()
        page.keyboard.press("Escape")
        # The list is read anew beside the receipt, and may come after it: one
        # that still offers to deliver it times out here.
        page.wait_for_selector("#reviews button.deliver", state="detached")
        assert page.evaluate("window.stayed === true"), "delivering again reloaded the page"
        checked.append("undelivered: the reason in the amber, opened again from the list and delivered to tall#41")

        # A batch an agent waits on: it has the review, no issue.
        fixture.await_review(second)
        load(f"/?batch={second}")
        comment("For the one waiting", 0.3)
        send("")
        said = overlay.inner_text()
        assert "The agent has it" in said and "tall#" not in said, said
        assert len(list(fixture.filed.iterdir())) == 1, "another issue was filed"
        commented = (fixture.scratch / "commented").read_text().split()
        assert commented == ["41"] * 6, f"the comments made: {commented}"
        checked.append("a review an agent waits on says the agent has it")
        context.close()
    return checked


if __name__ == "__main__":
    run("receipt", __doc__, check)
