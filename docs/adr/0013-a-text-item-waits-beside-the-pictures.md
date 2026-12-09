# 0013. A text item waits beside the pictures

Status: accepted, 2026-12-07; amended 2026-12-08 by ADR 0022 (judged on the desk) and ADR 0028 (those judged listed there), and 2026-12-09 by ADR 0033 (a review joins an issue). Amends ADR 0011's "Pictures first".

## Decision

What waits for the owner's verdict is a picture, or a text item: an expectation an agent wrote and nobody agreed on yet, such as "the export says how many meals it holds". Both wait in one inbox.

- A text item is a project's, as a picture is (ADR 0001): a one-line title, a Markdown body, at most one image version it is about (the path and version `lightbox add` answered), its submitter, worktree, branch and commit.
- `lightbox add-text` adds one from inside the repo's worktree, a command of its own beside `add`: it takes no files, and its answer names one item, `{"text": <id>, "project": "…"}`.
- Its verdict is of its own kind: accept (the expectation holds now, and the submitter turns it into a baseline) or ignore, which needs a note saying why. It is judged once: it waits until a submitted review judges it, then never again.
- `lightbox inbox` counts the text items waiting under `pending`, as `text`, beside the pictures; the desk has one row for a project's, which opens them to read and judge in place, and those judged are folded under it with their verdicts.
- A text verdict goes in a review, as a picture's does, and goes back the same way: the review joins the review issue under way on the checkout, or is filed as a new one (ADR 0033), or reaches the `lightbox review` waiting on it. `feedback` prints each text verdict once, under `texts`; `lightbox done --text <id>` closes it with a note.
- Still not decided: showing an agent's use of a CLI as a transcript or a recording.

## Why

The owner, 2026-12-07: what waits for his verdict has one home, lightbox's inbox. trot-cli records suggestions, expectations nobody agreed on yet with the flow and step they belong to and sometimes a screenshot; a second queue in trot-cli would give the owner two places to look.

A command of its own over a kind on `add`: `add` takes paths and answers what became of each image, and a text item has neither. A verdict of its own over pass and needs change: a text item has no next version to wait for, so "needs change" has nothing to wait on. Undo: drop the command, and its tables stay unread.
