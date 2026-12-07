# The pages' design: a light table

lightbox's pages are a light table: a person lays out the screenshots agents rendered, sees what changed and marks them up, as a photo editor judges a contact sheet with a grease pencil. They judge many fast, mostly on a wide screen: the pictures dominate, the rest recedes.

Every value is a custom property in `:root` of `crates/lightbox/src/web/page.css`, its dark appearance below it; no rule or script writes a colour or size of its own.

## Palette

- **Table**, the ground: a mid grey, never white, so a light app's screenshot and a dark one's both stand off it; graphite in the dark.
- **Sheet**, a surface on the table (the review panel, a field): a step lighter than the table.
- **Ink** and **quiet ink**: text, and what the eye may skip (meta, captions, counts).
- **Pencil**, the one accent: a grease-pencil red for what asks to be looked at: a change, a mark, a differing pixel, what is not sent, the focus ring.
- **Outcomes**, one hue each, nowhere else: new a print-blue, pass and done a green, needs change and undelivered an amber, a clash and another variant a violet; unchanged is quiet ink.

## Type

The system's sans (`system-ui`), no web font. Four sizes: small for captions and meta, body, section, title. Titles heavy and tight, sections semibold; numbers that line up (counts, times) are tabular. Words are sentence case: no all-caps labels, no monospace but for what is code.

## Space and shape

A 4 px step (4, 8, 12, 16, 24, 32, 48). The page takes the full window, its gutter 16 px on a phone, 32 px wide. A picture lies on the table as a print: square, a hairline edge, its caption under it, no card. Panels and fields have a small radius; nothing has a shadow.

## Layout

Lists are full-width tables, each cell on one line (a phone wraps the first), counts in words ("8 changed, 1 clash"). A batch is a grid as wide as the window, a flow a strip of its steps, each row level. Chosen languages lie side by side, the others behind a button.

A comparison sets the baseline, this version and their overlay side by side at one scale, each at its column's width, never cut to a height; a toggle shows the actual size.

On the version commented, a drag draws a box in the pencil (a click a point), its comment written in a box beside the mark, never a dialog.

The review is a sheet beside the pictures judged (ADR 0014): a column at the right, always in view, folding to an edge with the count; on a phone a bar at the foot, opening as a sheet. Each record is a crop around its numbered mark, a new one edged in the pencil; what is not sent is said above the summary.

A submit opens its receipt, a sheet over the dimmed page (at a phone's foot), drawn from what the server holds: per review, where it went (undelivered first), the issue, the summary, each comment beside its crop, its state and the agent's note under it; the issue's text folded. Closed, the page is as it was; each review listed reopens it.

## Tone

Plain, the person's words: what a thing is, what a button does ("Deliver again"). Motion: none.
