# 0021. The inbox is a desk

Status: accepted, 2026-12-08. Amends ADR 0011 (the first page), ADR 0017 (where a card opens) and ADR 0018 (the button's name).

## Decision

`serve`'s first page is the desk: one window in which nothing navigates away.

- The list, at the left: every project with something waiting, in the inbox's order, by its repo's name (`owner/repo` where two share it), its cards under it (ADR 0017's, dealt by the same function), each a small crop of what tells it apart, around its largest visible change (ADR 0020), else its cover, with its name and counts. How many cards are left, at the top. A card passed stays, dimmed and ticked, until the page is loaded again.
- The flow, across the top: its name, description, and its steps as a strip of small pictures, numbered and named; a step no test draws is shown as such.
- The picture, the rest of the window: the baseline and this version side by side, as large as fit, the change outlined; new, changed to no eye, or the baseline hidden, this version alone. Beside it the step's name, what changed, its description, the step's other states, the variants it is also drawn in (the languages chosen first, the others behind a button, ADR 0012), and a close-up of the change.
- "Pass this flow" ("Pass this screen", "Pass these pictures") is ADR 0018's press under a new name, on the desk and the project inbox page alike, with its Undo; on the desk it goes on to the next card waiting.
- Keys, named on their buttons: left and right a step, up and down a state, J and K a card, P pass, B hides or shows the baseline. Never while typing.
- Each card and picture has an address; reload and Back keep the place.
- A picture links to its comparison page, where it is commented on until the desk has comments of its own. A project's inbox page stays, linked from the list, for that and for text items, clashes and awaited reviews; a project with only such things waiting is listed, linked there. On the first page a card opens in the desk, not in place.
- On a phone's width: the list, then the card on a screen of its own; the page never scrolls sideways.
- `/api/` answers the inbox under `"inbox"`, as `lightbox inbox` does, and each project's cards laid out under `"desk"`; the page carries that view once, and draws only the pictures in view.

## Why

The owner chose the redesign on 2026-12-07 in the control session, from three prototypes over their own store (branch prototype/redesign): the desk (A), one picture at a time (B), a wall of every flow (C). 「选 A」, then 「按照你的推荐」, the recommendation: A, with B's look back at the baseline and C's close-up of the change.

Seen before it: the first page was a table of project names with no picture; each project's inbox was a page of its own; a picture was judged by leaving for its comparison and coming back; the review panel took a quarter of a 1440 px window while empty; covers repeated (chessmirror's 13 flows showed 9 distinct ones).

Undo: `/` draws ADR 0011's table again from `"inbox"`; the desk's view and script go.
