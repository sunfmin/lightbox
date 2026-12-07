# 0014. The review is a panel beside the pictures, one draft per project

Status: accepted, 2026-12-07; amended 2026-12-08 (the desk's column) and by ADR 0022 (a text item and a clash judged on it).

## Decision

- On every page where a person judges or comments (a batch, a comparison), the review is a panel beside the pictures, never a form at the page's foot. Each comment, verdict and text item judged is a record in it the moment it is saved, and what is not sent is counted beside the summary and on the one submit button, both always in view (docs/design.md, Layout).
- A project has one draft, whatever page it was written on, kept in the browser's `localStorage` under `lightbox-draft-<project>`. Each version in it keeps the batch it was judged in, and submitting sends one review per batch; the text items go in one review of no batch (ADR 0013). Drafts under the old keys, one per batch, per project's inbox and for versions reviewed on their own, are moved into it on the first load.
- The project list names each project's count not sent, linked to the desk, which gathers them in its column.
- A comment is not sent when it is saved: it is gathered, and the person submits the review.
- No page asks in a browser dialog, on leaving either: the draft is kept, so leaving loses nothing.
- On the desk (ADR 0021) the review is a column that appears with the first record and holds every project's draft, by project: each comment drawn on its picture a record (crop, words, flow, a way back, Remove), each text item judged and each verdict on a clash one too, a summary behind "Add a summary". One button sends every draft, a comment as needs change; what fails stays, with why. The list counts each card's comments not sent.

## Why

The owner, 2026-12-07, after a comment they drew never became an issue: nothing told them to submit at the foot of the page, below pictures as tall as the column makes them, so what they wrote was lost; a panel at the side should gain a record with each box drawn. A comment written on a comparison opened without `?batch=` was kept under a key no other page read.

The draft stays in the browser, not the store: what lost the comment was that nobody could see it, not where it was kept, and a draft in the store adds a table and commands for one person on one browser. Undo: move the draft behind a command; its shape is already `submit`'s.

Gathered, not sent on save: ADR 0001 makes one review one issue, and an issue per box would start a worker for each. Undo: submit on save.

The desk's column: the owner chose the desk with comments on it, 2026-12-07 (「选 A」, 「按照你的推荐」). An empty panel took a quarter of the window; one column for all, as the desk shows every project. No verdict per picture there, but on a clash, which no card passes: 1 of 3022 was ever judged one by one (ADR 0018). Undo: the desk links to the comparison page again.
