# /// script
# requires-python = ">=3.12"
# dependencies = ["playwright==1.65.3", "pillow==12.0.0"]
# ///
"""The step chosen in the desk's strip, tested in the page picture run's
browser: its ring is seen whatever colour the picture in it is.

    uv run pictures/chosen.py [--binary target/debug/lightbox]

It adds one picture of each colour in `COLOURS` to a store of its own, each a
step of one card, serves it, and on the desk, light and dark, chooses each in
turn and checks the pixels drawn left of, over and right of its picture:

- a ring of the desk's ink goes round it, and what is on either side of the
  ring, the picture's side too, contrasts with it by `CONTRAST` or more;
- focused by the keyboard, it has the pencil's ring as well, and keeps its own.

It prints one JSON object and exits 1 on the first check that fails. Like
pictures.py it is not in `./gate.sh`: a browser is too slow for the fast gate.
"""

import io
from itertools import groupby

from PIL import Image, ImageColor

from annotate import run
from pictures import APPEARANCES, Fixture, Served, loaded

# The pictures: the darkest and the lightest, the ink of each appearance, a
# mid grey and the pencil's red.
COLOURS = ["#000000", "#ffffff", "#1c2025", "#e7e9ec", "#808080", "#cf3426"]

# What WCAG asks of a mark that is no text, against what is beside it.
CONTRAST = 3

# How far out of the picture is looked at, in px: past every ring, and short
# of the next step's picture.
OUT = 8


def check(fixture: Fixture) -> list:
    repo = fixture.repo("colours", "https://example.test/fixtures/colours")
    shots = repo / "shots"
    shots.mkdir()
    for n, colour in enumerate(COLOURS):
        Image.new("RGB", (400, 300), colour).save(shots / f"{n}.png")
    fixture.run(["add", "--submitter", "chosen test", str(shots)], cwd=repo)
    (project,) = fixture.project_ids().values()
    checked = []
    with Served(fixture, fixture.env) as served:
        for appearance in APPEARANCES:
            page = fixture.browser.new_page(viewport={"width": 1440, "height": 900}, color_scheme=appearance)
            page.goto(f"{served.url}/?project={project}")
            steps = page.locator(".desk .run button")
            steps.first.wait_for()
            assert steps.count() == len(COLOURS), f"{steps.count()} steps of {len(COLOURS)} pictures"
            ink, pencil = (ImageColor.getrgb(page.evaluate(
                f"getComputedStyle(document.documentElement).getPropertyValue('--{name}').trim()")) for name in ("ink", "pencil"))
            for n, colour in enumerate(COLOURS):
                steps.nth(n).click()
                page.mouse.move(0, 0)
                loaded(page)
                for side, bands in around(page).items():
                    where = f"{colour} on the {appearance} desk, {side}: {bands}"
                    assert ink in bands[1:-1], f"no ring apart from the picture: {where}"
                    at = bands.index(ink, 1)
                    least = min(contrast(ink, bands[at - 1]), contrast(ink, bands[at + 1]))
                    assert least >= CONTRAST, f"the ring contrasts by {least:.1f} with what is beside it: {where}"
                # Off it and back by the keyboard, so the browser shows focus.
                page.locator(".desk .run [aria-current]").focus()
                page.keyboard.press("Tab")
                page.keyboard.press("Shift+Tab")
                for side, bands in around(page).items():
                    assert ink in bands[1:] and pencil in bands[1:], \
                        f"focused, not both rings: {colour} on the {appearance} desk, {side}: {bands}"
            page.close()
            checked.append(f"{len(COLOURS)} colours on the {appearance} desk")
    return checked


def around(page) -> dict:
    """The colours met going out from the chosen step's picture, its own
    first, each once where it is many pixels wide, by the side gone out of."""
    box = page.locator(".desk .run [aria-current] img").bounding_box()
    shot = Image.open(io.BytesIO(page.screenshot())).convert("RGB")
    left, top = round(box["x"]), round(box["y"])
    right, middle = round(box["x"] + box["width"]), round(box["y"] + box["height"] / 2)
    ways = {
        "left": [(left + 1 - n, middle) for n in range(OUT + 2)],
        "top": [((left + right) // 2, top + 1 - n) for n in range(OUT + 2)],
        "right": [(right - 2 + n, middle) for n in range(OUT + 2)],
    }
    return {side: [colour for colour, _ in groupby(map(shot.getpixel, way))] for side, way in ways.items()}


def contrast(one: tuple, other: tuple) -> float:
    """WCAG's contrast ratio of two colours, 1 to 21."""
    def luminance(colour: tuple) -> float:
        red, green, blue = (c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in (v / 255 for v in colour))
        return 0.2126 * red + 0.7152 * green + 0.0722 * blue
    light, dark = sorted((luminance(one), luminance(other)), reverse=True)
    return (light + 0.05) / (dark + 0.05)


if __name__ == "__main__":
    run("chosen", __doc__, check)
