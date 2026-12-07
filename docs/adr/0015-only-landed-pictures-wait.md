# 0015. Only landed pictures wait

Status: accepted, 2026-12-07. Amends ADR 0011's inbox; ADR 0016 takes out what is no longer drawn.

## Decision

What waits in the inbox, in the one query `lightbox inbox` and the pages share, is what landed.

- An image's waiting version is the latest one a landed batch saw. A batch has landed once its commit is reachable from its project's proving branch: git answers it (`merge-base --is-ancestor`) in the project's checkout, the one `factorium checkout list` names whose origin is the project's, against origin's proving branch as last fetched. Asked until true, then kept: a batch added before its commit lands waits from the landing on, with no new `add`. A newer version not landed neither hides nor replaces the landed one waiting.
- Landing worktrees are detached, so ancestry says it, not a branch name.
- A batch rendered from a worktree with changes not committed never lands, whatever its commit. `add` says so, since only the client sees git (ADR 0003); the files it is given do not count. Batches stored before are taken as clean.
- A project with no checkout on the host, or no proving branch, has no landing to wait for: every batch counts.
- A review an agent waits on (ADR 0005) is in the inbox, landed or not, listed first.
- The batch, flow and image pages still show every picture.

## Why

The owner, control session, 2026-12-07: 「inbox 的内容简直是太多了」, and of the rules proposed, 「其余都按推荐」. Their store that evening: 3022 images waiting (rollmind 2087, imealagent 470, chessmirror 293, lightbox 100, three others 72), one verdict ever given. About 70 of 126 batches came from a worker's worktree or a backfill, not a landing.

Measured with `lightbox inbox | jq -c '[.inbox[] | {(.project): (.pending | add)}] | add'` on a copy of that store: 3050 waiting before, 1953 after, with `zh` chosen (ADR 0012). The batches stored before are taken as clean, so this rule holds back only those added from now on, and those whose commit never landed (a red landing's).

Undo: count every batch again, as before.
