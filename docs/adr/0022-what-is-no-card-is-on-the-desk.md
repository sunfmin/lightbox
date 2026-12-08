# 0022. What is no card is on the desk too

Status: accepted, 2026-12-08; amended the same day by ADR 0026 (text items before the cards, clashes last and without a verdict, the languages over the flow). Amends ADR 0021, and where a project's inbox page stood in ADR 0011, 0012, 0013, 0014 and 0017.

## Decision

The desk is the only inbox: a project has no inbox page of its own.

- In the list, under its project: first each review an agent waits on (ADR 0005), marked so, leading to its batch; then the cards; then "Text to agree on" (ADR 0013) and "Clashes" (ADR 0010), one row each with its count, however many there are. A project with only such things is listed.
- The text items open one under the other, each with Accept, Ignore and a note.
- The clashes open as a card does, each a step: the two pictures side by side, the variant set of each, what to fix, Pass and Needs change. They are commented on as any picture.
- Each judged is a record in the column (ADR 0014), sent with the rest; the row's count then falls. No press passes them all, and they are not counted among the cards left.
- The languages (ADR 0012) are chosen over the list, from every project's.
- `/projects/<id>/inbox`, which others have kept, leads to the desk at that project, `/?project=<id>`, which `lightbox inbox` answers as `page`; with nothing waiting there, it says so.

## Why

Once flows were judged and commented on at the desk, the project inbox page remained only for what is no card: text items, awaited reviews, and clashes, of which rollmind had 373. Two inboxes would be two homes for what waits. The owner chose the desk for all of it on 2026-12-07, in the control session (ADR 0021).

A verdict on a clash, though the desk gives none on a card's picture: no card passes a clash, so without one it would wait until its path is fixed.

Undo: a page per project lists its text items and clashes again, linked from the desk.
