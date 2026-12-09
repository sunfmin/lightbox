# 0009. The app's repo declares its flows; the pages open with them

Status: accepted, 2026-12-06; amended 2026-12-08 by ADR 0028 (no batch or flows page: each flow is a card on the desk) and 2026-12-09 by ADR 0031 (the file says its labels' `language`; what the flows leave out is a gap). Builds on ADR 0007's screen states; ADR 0016 says when a flow is deleted.

## Decision

A flow is an ordered list of steps, each a screen state (ADR 0007) with a name and a one-line description in the app's own words. The app's repo declares its flows in one file, lightbox.flows.json at the worktree's root; lightbox only reads it, and `lightbox add --help` is its only description; how to work the flows out is `lightbox help flows`.

- `add` reads the file on the client (ADR 0003) and sends the flows with the batch; `batches.flows` keeps them, a JSON array, as of that batch, null for a repo without the file. A file `add` cannot read is refused (`bad_flows`), never sent in part.
- The batch page opens with one strip per flow, its steps in order: a step the batch rendered shows its representative picture, marked when the batch made it new or changed it; one it did not shows the project's latest picture of it up to that batch; one no batch rendered is a gap. Every step is shown, unchanged or not. Then the screen states no step is, then the pictures no manifest named. A batch without flows answers the page it answered before.
- A project's flows page shows the flows of the latest batch on one branch that declared any, each step with the latest picture a batch on that branch rendered. The branch is `?branch=`, else `proving`, the lineage factorium proves each change on: lightbox records each batch's branch, not which commits a branch holds, so the lineage is the branch's batches.

## Why

A batch is the pictures of one `add`, and its size follows the test suite that ran (373 pictures in one rollmind run, 6 or 468 in others); the owner wants to read the app's business flows, which screens a user walks through and how a batch changed them. The flows are the app's fact: declared in its repo, a step can name a screen state no test renders yet, which the page shows as a gap. Written on each render test, a flow could not name such a step; taken from trot flow scripts, rollmind has none. The owner agreed to a file in the app's repo on 2026-12-06.
