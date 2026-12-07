# /// script
# requires-python = ">=3.12"
# dependencies = ["playwright==1.65.3"]
# ///
"""An inbox's "Looked through", tested in the page picture run's browser: one
press passes what a card shows without a comment, with Undo in its place.

    uv run pictures/looked.py [--binary target/debug/lightbox]

It builds the page picture run's fixture store (pictures.py), serves it, and
on the harbor project's inbox page, English alone chosen, checks:

- pressed on a closed card, the card leaves without opening, and a line in
  its place says how many states were passed; `lightbox inbox` counts one
  card less, and no issue is filed;
- Undo brings the card back, and what it passes is what it passed before;
- pressed with a comment drafted on one picture, that picture alone is not
  passed: it is in the review panel as needs change, and the card stays with
  it alone to pass; submitted from the panel, the card leaves and one issue is
  filed;
- a verdict is still drafted from a card dealt anew;
- a press refused says why on the card, which stays;
- no `prompt`, `confirm` or `alert` is used.

It prints one JSON object and exits 1 on the first check that fails. Like
pictures.py it is not in `./gate.sh`: a browser is too slow for the fast
gate.
"""

import json

from annotate import run
from panel import DIALOGS
from pictures import HARBOR, Served


def check(fixture) -> list:
    pages = fixture.build()
    path, draft = next((path, draft) for page, state, path, draft, _ in pages if (page, state) == ("inbox", "looked-commented"))
    fixture.run(["languages", "en"])
    project = draft["project"]
    checked = []

    def cards() -> int:
        inbox = fixture.run(["inbox"])["inbox"]
        return next((row["cards"] for row in inbox if "https://" + row["project"] == HARBOR), 0)

    with Served(fixture, fixture.env) as served:
        context = fixture.browser.new_context(viewport={"width": 1440, "height": 900})
        context.add_init_script(DIALOGS)
        page = context.new_page()
        page.goto(f"{served.url}{path}")
        card = page.locator("details.card[data-key^='flow:']").first
        key = card.get_attribute("data-key")
        card = page.locator(f"details.card[data-key={json.dumps(key)}]")
        looked = card.locator("button.looked")
        passes = lambda: json.loads(looked.get_attribute("data-passes"))
        line, undo = page.locator(".passed"), page.get_by_role("button", name="Undo")
        before, count, filed = passes(), cards(), len(list(fixture.filed.iterdir()))
        assert page.locator("details.card").count() == count, f"{count} cards counted"

        looked.click()
        undo.wait_for()
        states = len({one["state"] for one in before})
        said = line.locator("p").text_content()
        assert said == f"{key.removeprefix('flow:')}: {states} states passed", said
        assert card.count() == 0 and page.locator("details.card[open]").count() == 0, "the card stayed, or one opened"
        assert page.locator("details.card").count() == cards() == count - 1, f"{cards()} cards wait"
        assert len(list(fixture.filed.iterdir())) == filed, "an issue was filed"
        checked.append(f"one press: “{said}”, {len(before)} pictures, {count} cards now {count - 1}, no issue")

        undo.click()
        card.wait_for()
        assert passes() == before and line.count() == 0 and cards() == count, "Undo did not restore what was passed"
        checked.append("Undo restores exactly what was passed")

        page.evaluate("([key, draft]) => localStorage.setItem(key, draft)", [f"lightbox-draft-{project}", json.dumps(
            dict(draft, images={id_: dict(one, verdict=None) for id_, one in draft["images"].items()}))])
        page.reload()
        (commented,) = draft["images"].values()
        looked.click()
        undo.wait_for()
        assert [(one["image"], one["version"]) for one in passes()] == [(commented["image"], commented["version"])], passes()
        said = line.locator("p").text_content()
        assert said.endswith(f": {states - 1} states passed; 1 picture in your review, to submit as needs change"), said
        assert page.locator(".record.verdict select").input_value() == "needs_change", "the panel holds no needs change"
        assert cards() == count, "the card left `lightbox inbox`"
        checked.append("a commented picture alone stays, as needs change in the panel")

        card.locator(":scope > summary .name").click()
        select = card.locator(f"select.verdict[data-image='{commented['image']}']").first
        select.evaluate("(select) => { select.closest('details').open = true; }")
        assert select.input_value() == "needs_change", "the card dealt anew does not show the draft"
        select.select_option("pass")
        assert page.locator(".record.verdict select").input_value() == "pass", "a verdict on it is not drafted"
        select.select_option("needs_change")
        checked.append("a card dealt anew takes a verdict")

        page.locator("aside#review button.submit").click()
        page.wait_for_selector("dialog.receipts[open]")
        card.wait_for(state="detached")
        assert cards() == count - 1 and len(list(fixture.filed.iterdir())) == filed + 1, "not one issue, or the card waits"
        checked.append("submitted, it is one issue and the card leaves")
        page.get_by_role("button", name="Close").click()

        page.route("**/api/submit", lambda route: route.fulfill(
            status=500, content_type="application/json", body='{"error": "the store is locked"}'), times=1)
        other = page.locator("details.card").first
        other.locator("button.looked").click()
        other.locator(".passed").wait_for()
        assert other.locator(".passed").text_content() == "the store is locked"
        assert other.locator("button.looked").is_enabled() and cards() == count - 1
        checked.append("a press refused says why, and the card stays")

        assert page.evaluate("window.dialogs ?? []") == [], "a browser dialog was used"
        checked.append("no browser dialog")
        context.close()
    return checked


if __name__ == "__main__":
    run("looked", __doc__, check)
