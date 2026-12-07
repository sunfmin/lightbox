# The pages' design: a light table

lightbox's pages are a light table: a person lays out the screenshots agents rendered, sees what changed, and marks them up, the way a photo editor judges a contact sheet with a grease pencil. They judge many pictures fast, on a wide screen mostly and a phone at times, so the pictures dominate and everything else recedes.

Every value below is a custom property in `:root` of `crates/lightbox/src/web/page.css`, with its dark appearance under `prefers-color-scheme: dark`; no rule there writes a colour or a size of its own, and the page's script reads the pencil from the same property.

## Palette

- **Table**, the page's ground: a neutral mid grey, never white, so a light app's screenshot and a dark one's both stand off it; graphite in the dark.
- **Sheet**, a surface laid on the table (the review panel, a field): a step lighter than the table; a step lighter than graphite in the dark.
- **Ink** and **quiet ink**: text, and what the eye may skip (meta, captions, counts).
- **Pencil**, the one accent: a grease-pencil red for whatever asks to be looked at, a change, a comment's mark, a differing pixel, the focus ring.
- **Outcomes**, one hue each and nowhere else: new a print-blue, pass and done a green, needs change and undelivered an amber, a clash and another variant a violet; unchanged is quiet ink.

## Type

The system's sans (`system-ui`), offline, no web font. Four sizes: small for captions and meta, body, section, page title. Titles are set heavy and tight, sections semibold; numbers that line up (counts, times) are tabular. Words are sentence case: no all-caps labels, no monospace but for what is code (a branch, a commit, a worktree).

## Space and shape

A 4 px step (4, 8, 12, 16, 24, 32, 48). The page uses the full window, its gutter 16 px on a phone and 32 px wide. A picture lies on the table as a print: square, a hairline edge, its caption under it, no card around it. Panels and fields have a small radius; nothing has a shadow.

## Layout

Lists are full-width tables, their columns sharing the window's width, each cell on one line (a phone wraps the first), counts in words ("8 changed, 1 clash", "1 variant"). A batch is a grid of pictures as wide as the window allows, a flow a strip of its steps in order, each row level. A picture in several chosen languages lies side by side, one print each; the languages not chosen are behind a button, spread over the table once open.

A comparison sets the baseline, this version and their overlay side by side at one scale, each fitted to its column's width and never cut to a height: a tall picture is shown large enough to aim at, and the page scrolls down; a toggle shows them at their actual pixels.

On the version commented, a drag draws a box in the pencil as it moves (a click is a point), and its comment is written in a box laid beside the mark, on the page, never in a browser dialog.

## Tone

Plain, sentence case, the person's words: what a thing is and what a button does ("Submit the review", "Deliver again"). Motion: none.
