# 0034. A change no eye sees is no version

Status: accepted, 2026-12-18. Amends ADR 0006's "`changed` means the content differs from that version's".

## Decision

- `add` answers a picture whose content differs from the version it is measured against, while no pixel of it differs visibly by ADR 0020's measure (more than 24 of 255, the same size), `unchanged`: `version` and `sha256` are that version's, and it writes no version and no blob.
- The kept version stays the one later batches are measured against, so differences under the measure never add up from run to run.
- A picture `add` cannot decode, or whose kept blob is gone, is measured by its bytes as before.

## Why

Found 2026-12-18 by a worker on mealagent, in its screen tests: the system's renderer draws one glass dialog in 4 ways from one layer tree, no pixel more than 3 of 255 apart, and each `add` that drew another of them made a version; that path had 34. Rendering it several times and keeping the commonest picture only lowers the rate (19 of 30), while lightbox already measures visible change for `aligned` and the desk.

Undo: `change`'s `unseen` argument always false, in `add`.
