# 0014. The review is a panel beside the pictures, one draft per project

Status: accepted, 2026-12-07.

## Decision

- On every page where a person judges or comments (a batch, a project's inbox, a comparison), the review is a panel beside the pictures, never a form at the page's foot. Each comment, verdict and text item judged is a record in it the moment it is saved, and what is not sent is counted beside the summary and on the one submit button, both always in view (docs/design.md, Layout).
- A project has one draft, whatever page it was written on, kept in the browser's `localStorage` under `lightbox-draft-<project>`. Each version in it keeps the batch it was judged in, and submitting sends one review per batch, as the inbox did; the text items go in one review of no batch (ADR 0013). Drafts under the old keys, one per batch, per project's inbox and for versions reviewed on their own, are moved into it on the first load.
- The first page and the project list name each project's count not sent, linked to its inbox.
- A comment is not sent when it is saved: it is gathered, and the person submits the review.
- No page asks in a browser dialog, on leaving either: the draft is kept, so leaving loses nothing.

## Why

The owner, 2026-12-07, after a comment they drew never became an issue: nothing told them to submit at the foot of the page, below pictures as tall as the column makes them, so what they wrote was lost; a panel at the side should gain a record with each box drawn. A comment written on a comparison opened without `?batch=` was kept under a key no other page read.

The draft stays in the browser, not the store: what lost the comment was that nobody could see it, not where it was kept, and a draft in the store adds a table and commands for one person on one browser. Undo: move the draft behind a command; its shape is already `submit`'s.

Gathered, not sent on save: ADR 0001 makes one review one issue, and an issue per box would start a worker for each. Undo: submit on save.
