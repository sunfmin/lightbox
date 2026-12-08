# 0021. The inbox is a desk

Status: accepted, 2026-12-08; amended the same day by ADR 0022 (the only inbox), ADR 0023 (this version alone, side by side a mode), ADR 0024 (a picture's height), ADR 0025 (one width and appearance), ADR 0026 (one project, no pass) and ADR 0028 (the only page, one batch on it). Amends ADR 0011 (the first page), ADR 0017 (where a card opens) and ADR 0018 (the button's name).

## Decision

`serve`'s first page is the desk: one window, nothing navigates away.

- The list, at the left: every project with something waiting, in the inbox's order, by its repo's name (`owner/repo` where two share it), its cards under it (ADR 0017's, dealt by the same function), each a small crop of what tells it apart, around its largest visible change (ADR 0020), else its cover, with its name and counts. How many cards are left, at the top. A card passed stays, dimmed and ticked, until the page is loaded again.
- The flow, across the top: its name, description, and its steps as a strip of small pictures, numbered and named; a step no test draws is shown as such.
- The picture, the rest of the window: the baseline and this version side by side, as wide as fit, the change outlined; new, changed to no eye, or the baseline hidden, this version alone. Beside it the step's name, what changed, its description, the step's other states, the variants it is also drawn in (the languages chosen first, the others behind a button, ADR 0012), and a close-up of the change.
- "Pass this flow" ("Pass this screen", "Pass these pictures") is ADR 0018's press under a new name, with its Undo; it goes on to the next card waiting.
- Keys, named on their buttons: left and right a step, up and down a state, J and K a card, P pass, B hides or shows the baseline, H held lays it in this version's place. Never while typing.
- Each card and picture has an address; reload and Back keep the place.
- This version is commented on in place (ADR 0014). Text items, clashes and awaited reviews are in the list too (ADR 0022).
- On a phone's width: the list, then the card on a screen of its own; the page never scrolls sideways.
- `/api/` answers the inbox under `"inbox"`, as `lightbox inbox` does, and each project's cards laid out under `"desk"`; the page carries that view once, and draws only the pictures in view.

## Why

The owner chose the redesign on 2026-12-07 in the control session, from three prototypes over their own store (branch prototype/redesign): the desk (A), one picture at a time (B), a wall of every flow (C). 「选 A」, then 「按照你的推荐」, the recommendation: A, with B's look back at the baseline and C's close-up of the change.

Seen before it: the first page was a table of project names with no picture; each project's inbox was a page of its own; a picture was judged by leaving for its comparison and coming back; the review panel took a quarter of a 1440 px window while empty; covers repeated (9 distinct over chessmirror's 13 flows).

Undo: `/` draws ADR 0011's table again from `"inbox"`; the desk's view and script go.
