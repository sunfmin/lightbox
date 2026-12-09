# The desk's design: a light table

The one page is a light table: a person lays out what agents rendered, sees what changed and marks it up with a grease pencil. Pictures dominate.

Every value is a custom property in `:root` of `crates/lightbox/src/web/page.css`, a colour's light and dark; nothing else writes one.

## Palette

- **Table**, the ground: a mid grey, never white, so light and dark screenshots stand off it; graphite in the dark.
- **Sheet**, a surface on the table: a step lighter.
- **Ink** and **quiet ink**: text, and what the eye may skip.
- **Pencil**, the one accent: a red for a change, a mark, the unsent, focus.
- **Outcomes**, one hue each: new a print-blue, pass and done a green, needs change and undelivered an amber, a clash and another variant a violet; unchanged is quiet ink.
- **Alignment** (ADR 0026), a dot with its words or title: never looked at a quiet ring, looked at half green, aligned full green, commented amber, acted on print-blue, changed pencil red, not drawn a dashed ring.

## Type

`system-ui`, no web font. Four sizes. Titles heavy and tight, sections semibold; numbers tabular. Sentence case; monospace only for code.

## Space and shape

A 4 px step. The page takes the full window. A picture lies on the table as a print: square, a hairline edge, its caption under it, no box. Panels and fields have a small radius; nothing has a shadow.

## Layout

The desk is of one project (ADR 0021, 0026, 0028). Its list is on the sheet: the switcher, which stays in place, the theme's button by it (ADR 0029), what is asked of the person, the cards by group, the aligned, the deleted and the clashes folded; each a crop of what put it there, with its steps' dots. Beside it the card's steps, a strip of numbered pictures, over its picture as wide as fits; its baseline beside it is a mode (ADR 0023). The switches of what is shown are at the top right. Buttons name their keys.

Beside the picture, in order: its level and what that rests on, hold to see before, the description, what was said, the states, the variants, the versions.

One batch is the same desk, narrowed: a band over the card says who asks and leads to the whole project. Each picture's dot is then what the batch did to it.

Side by side, the baseline and this version are at one scale. A change says how much in quiet ink (ADR 0020) and outlines where, dashed in the pencil, unless that is most of it. A drag draws a box in the pencil (a click a point), its comment beside the mark, never in a dialog.

The review is one column at the right (ADR 0014), only while something is not sent; it folds to an edge, on a narrow window to a bar at the foot. A submit opens its receipt.

## Names and tone

A picture is its flow and step, else its screen and state in words, else its file; its path is in quiet ink. A project is its repo's name. An outcome, verdict or state is one word everywhere, in its hue ("Needs change").

Plain, the person's words: what a button does ("Deliver again"). What cannot be guessed is a few words beside the thing. Motion: none.
