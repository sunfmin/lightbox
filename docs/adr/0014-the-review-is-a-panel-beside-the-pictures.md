# 0014. The review is a panel beside the pictures, one draft per project

Status: accepted, 2026-12-07; amended 2026-12-08 (one column, the desk's, on every page that judges) and by ADR 0022 (a text item and a clash judged on it) and ADR 0028 (the desk is the only page), and 2026-12-09 (why a comment is gathered).

## Decision

- On the desk, the whole project or one batch of it open, the review is one column beside the pictures, never a form at the page's foot. It is there only while something is not sent, and holds every project's draft, by project. Each comment, verdict and text item judged is a record in it the moment it is saved (crop, words, name, a way back, what is done with it); what is not sent is counted at its head and on its one button, both always in view (docs/design.md, Layout).
- The button sends every draft, a comment with no verdict as needs change; what fails stays, with why.
- A summary is behind "Add a summary"; "Submit review", of one an agent waits on, opens the column for one when nothing else is written.
- A project has one draft, whatever was open when it was written, kept in the browser's `localStorage` under `lightbox-draft-<project>`. Each version in it keeps the batch it was judged in, and submitting sends one review per batch; the text items go in one review of no batch (ADR 0013).
- A comment is not sent when it is saved: it is gathered, and the person submits the review.
- No page asks in a browser dialog, on leaving either: the draft is kept, so leaving loses nothing.
- The desk's list (ADR 0021) counts each card's comments not sent.

## Why

The owner, 2026-12-07, after a comment they drew never became an issue: nothing told them to submit at the foot of the page, below pictures as tall as the column makes them, so what they wrote was lost; a panel at the side should gain a record with each box drawn. A comment written on a comparison opened without `?batch=` was kept under a key no other page read.

The draft stays in the browser, not the store: what lost the comment was that nobody could see it, not where it was kept, and a draft in the store adds a table and commands for one person on one browser. Undo: move the draft behind a command; its shape is already `submit`'s.

Gathered, not sent on save: before submitting, the person can still change or take back a comment, and the agent gets a whole set at once. The owner kept the submit step, 2026-12-09, when a review came to join the issue under way (ADR 0033). Undo: submit on save.

The column: the owner chose the desk with comments on it, 2026-12-07 (「选 A」, 「按照你的推荐」). An empty panel took a quarter of the window; one column for all, as the desk shows every project, and the same one on the other pages, or they read as another tool. No verdict per picture on the desk, but on a clash, which no card passes: 1 of 3022 was ever judged one by one (ADR 0018).
