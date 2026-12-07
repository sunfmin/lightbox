# The pages' design: a light table

lightbox's pages are a light table: a person lays out what agents rendered, sees what changed and marks it up, as a photo editor judges a contact sheet with a grease pencil. They judge fast, mostly on a wide screen: pictures dominate.

Every value is a custom property in `:root` of `crates/lightbox/src/web/page.css`, its dark appearance below it; nothing else writes a colour or size.

## Palette

- **Table**, the ground: a mid grey, never white, so light and dark screenshots stand off it; graphite in the dark.
- **Sheet**, a surface on the table: a step lighter.
- **Ink** and **quiet ink**: text, and what the eye may skip.
- **Pencil**, the one accent: a red for what asks to be looked at: a change, a mark, a differing pixel, what is not sent, the focus ring.
- **Outcomes**, one hue each, nowhere else: new a print-blue, pass and done a green, needs change and undelivered an amber, a clash and another variant a violet; unchanged is quiet ink.

## Type

`system-ui`, no web font. Four sizes. Titles heavy and tight, sections semibold; numbers tabular. Sentence case; monospace only for code.

## Space and shape

A 4 px step. The page takes the full window. A picture lies on the table as a print: square, a hairline edge, its caption under it, no box. Panels and fields have a small radius; nothing has a shadow.

## Layout

The first page is a desk (ADR 0021), one window: at the left the list on the sheet, each card a small crop of what tells it apart, one passed dimmed and ticked; beside it the card's steps, a strip of numbered pictures, over its picture on the table as large as fits, the baseline beside it. Keys are named on their buttons. A phone shows the list, then the card alone.

Holding H lays the baseline in this version's place, at its scale. A small change is enlarged, before over now, in the room the pictures leave, else beside the step's words; not one resized or covering most.

Other lists are full-width tables, counts in words. A batch is a grid as wide as the window, a flow a strip of numbered steps. Chosen languages lie side by side, the others behind a button.

A comparison sets the baseline, this version and their overlay side by side at one scale; a toggle shows the actual size. A changed picture says how much in quiet ink ("2.8% changed", ADR 0020) and outlines where, dashed in the pencil, unless that is most of it.

On a version, the desk's too, a drag draws a box in the pencil (a click a point), its comment beside the mark, never in a dialog.

The review is a sheet beside the pictures (ADR 0014): a column at the right, folding to an edge with its count; on a phone a bar at the foot. On the desk it comes with the first record, every project's under its name. Each record is a crop around its numbered mark, a new one edged in the pencil.

A submit opens its receipt over the dimmed page: per review where it went, undelivered first, the issue, the summary, each comment with its state.

## Tone

Plain, the person's words: what a button does ("Deliver again"). Motion: none.
