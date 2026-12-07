# The pages' design: a light table

lightbox's pages are a light table: a person lays out the screenshots agents rendered, sees what changed and marks them up, as a photo editor judges a contact sheet with a grease pencil. They judge many pictures fast, on a wide screen mostly, a phone at times: the pictures dominate, the rest recedes.

Every value below is a custom property in `:root` of `crates/lightbox/src/web/page.css`, its dark appearance under `prefers-color-scheme: dark`; no rule writes a colour or size of its own, and the script reads the pencil from the property.

## Palette

- **Table**, the ground: a mid grey, never white, so a light app's screenshot and a dark one's both stand off it; graphite in the dark.
- **Sheet**, a surface on the table (the review panel, a field): a step lighter than the table.
- **Ink** and **quiet ink**: text, and what the eye may skip (meta, captions, counts).
- **Pencil**, the one accent: a grease-pencil red for what asks to be looked at: a change, a mark, a differing pixel, what is not sent, the focus ring.
- **Outcomes**, one hue each, nowhere else: new a print-blue, pass and done a green, needs change and undelivered an amber, a clash and another variant a violet; unchanged is quiet ink.

## Type

The system's sans (`system-ui`), no web font. Four sizes: small for captions and meta, body, section, title. Titles heavy and tight, sections semibold; numbers that line up (counts, times) are tabular. Words are sentence case: no all-caps labels, no monospace but for what is code (a branch, a commit, a worktree).

## Space and shape

A 4 px step (4, 8, 12, 16, 24, 32, 48). The page takes the full window, its gutter 16 px on a phone, 32 px wide. A picture lies on the table as a print: square, a hairline edge, its caption under it, no card. Panels and fields have a small radius; nothing has a shadow.

## Layout

Lists are full-width tables, each cell on one line (a phone wraps the first), counts in words ("8 changed, 1 clash", "1 variant"). A batch is a grid of pictures as wide as the window allows, a flow a strip of its steps, each row level. A picture in several chosen languages lies side by side; those not chosen are behind a button, spread over the table once open.

A comparison sets the baseline, this version and their overlay side by side at one scale, each at its column's width, never cut to a height: a tall one large enough to aim at, the page scrolling; a toggle shows the actual size.

On the version commented, a drag draws a box in the pencil (a click a point), its comment written in a box beside the mark, never a dialog.

Where pictures are judged, the review is a sheet beside them (ADR 0014): a column at the right that stays in view, folded to an edge showing the count; on a phone a bar at the foot, opening as a sheet. Each record is a crop around its numbered mark, a new one edged in the pencil; what is not sent is said above the summary.

## Tone

Plain, the person's words: what a thing is and what a button does ("Submit the review", "Deliver again"). Motion: none.
