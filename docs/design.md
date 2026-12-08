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

The first page is a desk (ADR 0021), one window: the list on the sheet, each card a crop of what tells it apart; beside it the card's steps, a strip of numbered pictures, over its picture as large as fits; its baseline beside it is a mode, off until chosen (ADR 0023). Buttons name their keys. A small change is enlarged, before over now. A phone shows the list, then the card.

Every other page opens with a bar on the sheet: the way back to the desk, to the card one came from, then the project. Its head is a name and what is done there, no paragraph. Lists are full-width tables, counts in words; a batch is a grid, a flow a strip of numbered steps. Chosen languages lie side by side, the others behind a button.

A comparison sets the baseline, this version and their overlay side by side at one scale; a toggle shows the actual size. A change says how much in quiet ink (ADR 0020) and outlines where, dashed in the pencil, unless that is most of it. A drag draws a box in the pencil (a click a point), its comment beside the mark, never in a dialog.

The review is one column (ADR 0014) at the right of the desk, a batch and a comparison, there only while something is not sent; it folds to an edge with its count, and on a narrow window is a bar at the foot. A submit opens its receipt over the dimmed page.

## Names and tone

A picture is its flow and step, else its screen and state in words, else its file; its path is in quiet ink. A project is its repo's name. An outcome, verdict or state is one word everywhere, in its hue ("Needs change").

Plain, the person's words: what a button does ("Deliver again"). What cannot be guessed is a few words beside the thing. Motion: none.
