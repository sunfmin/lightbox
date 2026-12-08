# 0020. A changed picture says how much changed, and where

Status: accepted, 2026-12-07; amended 2026-12-08 by ADR 0026 (on the desk, against the version last looked at) and ADR 0028 (no comparison page, no overlay).

## Decision

- A version beside its baseline carries its difference (`lightbox_core::difference`): another size, no visible change, or how many pixels differ visibly and the box that holds them. A pixel differs visibly when one of its channels, red, green, blue or alpha, differs by more than 24 of 255 (`VISIBLE`).
- The desk says it beside "changed", in quiet ink: "2.8% changed" (to a tenth of a percent, rounded down, "Under 0.1% changed" below it), "Changed size", "No visible change". The picture open outlines the box, dashed in the pencil, unless it covers more than half the picture.
- Another size is known from the versions' sizes at once. The rest is measured from the two blobs once, by `serve`, on a thread apart from the page that first shows the pair, and kept in `differences/` beside the store, a cache: deleted, it is measured again. Until then the view leaves it out. A change to how it is measured gives the directory another name.
- A picture with no visible change still waits, and is passed with its card: only a press passes a picture (ADR 0018), and a threshold must not judge in the owner's place.

## Why

"Changed" meant only that the bytes differ. Of the 367 distinct pairs of baseline and version shown as changed in the owner's inbox on 2026-12-07, 54 had no visible pixel, 147 differed visibly in under 1% of their pixels, and 74 changed size; image 2815 v3 against v2 differs in 14 of 3162132 pixels. The pages gave all of them one word, and nothing said where to look. Measured by the redesign prototype's diffs.py (branch prototype/redesign, uv run prototype/redesign/diffs.py against a running `serve`), which compares red, green and blue at the same threshold.

It took that prototype 17 s of CPU for the 367 pairs: no page may wait on it. Two pictures are immutable, so what they differ by is derived once and never goes stale.

Undo: the pages and views drop the difference, and `differences/` is deleted. To let pictures with no visible change stop waiting, amend this ADR and ADR 0018.
