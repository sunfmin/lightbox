# /// script
# requires-python = ">=3.12"
# dependencies = ["playwright==1.65.3"]
# ///
"""The inbox's cards, tested in the page picture run's browser: closed, one
picture each; opened, every step's picture with its number, state and
description in view.

    uv run pictures/cards.py [--binary target/debug/lightbox]

It builds the page picture run's fixture store (pictures.py), serves it,
and on the harbor project's inbox page, in a window 1440 px wide and 900
tall, checks:

- closed, each card shows exactly one picture;
- a card opened keeps the page where it was, and each step of its strip
  shows its number, its name and its description, in view with its
  picture once scrolled to;
- a step's fold opens the states under it as a row of their own, each
  named in words over its picture;
- the cards open stay open after going to a comparison and back.

It prints one JSON object and exits 1 on the first check that fails. Like
pictures.py it is not in `./gate.sh`: a browser is too slow for the fast
gate.
"""

import json

from annotate import run
from pictures import Served

# For each step of the open card's strip: whether its number, name,
# picture and description are each shown and wholly in the window, once
# its picture is scrolled to.
STEPS = """(card) => [...card.querySelectorAll(":scope > .flow > ol.strip > li")].map((step) => {
  step.querySelector("figure").scrollIntoView({block: "nearest", inline: "nearest"});
  const seen = (part) => {
    if (!part || !part.checkVisibility()) return false;
    const box = part.getBoundingClientRect();
    return box.width > 0 && box.top >= 0 && box.left >= 0 && box.bottom <= innerHeight && box.right <= innerWidth;
  };
  const caption = step.querySelector("figcaption");
  return {
    number: step.querySelector(".number")?.textContent ?? null,
    name: step.querySelector(":scope > p > b:not(.number)")?.textContent ?? null,
    description: caption?.firstChild?.textContent ?? null,
    seen: [".number", ":scope > p > b:not(.number)", "figure img, figure figcaption", "figcaption"]
      .map((selector) => seen(step.querySelector(selector))),
  };
})"""


def check(fixture) -> list:
    pages = fixture.build()
    path = next(path for page, state, path, _, _ in pages if (page, state) == ("inbox", "languages"))
    checked = []
    with Served(fixture, fixture.env) as served:
        context = fixture.browser.new_context(viewport={"width": 1440, "height": 900})
        page = context.new_page()
        page.goto(f"{served.url}{path}")
        cards = page.locator("details.card")
        count = cards.count()
        assert count >= 3, f"{count} cards"
        for at in range(count):
            shown = cards.nth(at).evaluate("(card) => [...card.querySelectorAll('img')].filter((img) => img.checkVisibility()).length")
            assert shown == 1, f"card {at} shows {shown} pictures closed"
        checked.append(f"closed, each of {count} cards shows one picture")

        flow = page.locator("details.card[data-key^='flow:']").first
        flow.scroll_into_view_if_needed()
        before = page.evaluate("scrollY")
        flow.locator(":scope > summary").click()
        assert page.evaluate("scrollY") == before, "opening the card moved the page"
        steps = flow.evaluate(STEPS)
        assert steps, "the open card shows no step"
        for at, step in enumerate(steps):
            assert step["number"] == str(at + 1), step
            assert step["name"] and step["description"], step
            assert all(step["seen"]), f"step {at + 1} is not all in view: {step}"
        checked.append(f"opened, the page stays; each of {len(steps)} steps shows its number, name, picture and description in view")

        fold = flow.locator("details.fold").first
        fold.locator(":scope > summary").click()
        under = fold.get_attribute("data-under")
        row = flow.locator(f".off[data-under='{under}']")
        # A details' toggle event comes a task after the click.
        row.wait_for(state="visible", timeout=2000)
        names = row.locator("ol.strip > li > p > b").all_text_contents()
        assert names and all(name[0].isupper() and "-" not in name for name in names), names
        assert row.locator("img").first.is_visible(), "the row's state has no picture shown"
        checked.append(f"the fold under step {under} opens a row of its own: {', '.join(names)}")

        key = flow.get_attribute("data-key")
        flow.locator(".flow > ol.strip > li figure a").first.click()
        page.wait_for_url("**/images/**")
        page.go_back()
        page.wait_for_selector("details.card")
        reopened = page.locator(f"details.card[data-key={json.dumps(key)}]")
        assert reopened.evaluate("(card) => card.open"), "the card closed on coming back"
        assert reopened.locator(f".off[data-under='{under}']").is_visible(), "the fold's row closed on coming back"
        checked.append("the card and its fold stay open after a comparison and back")
        context.close()
    return checked


if __name__ == "__main__":
    run("cards", __doc__, check)
