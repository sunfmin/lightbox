# 0011. lightbox is the owner's acceptance desk

Status: accepted, 2026-12-06; amended 2026-12-07 by ADR 0012, ADR 0015, ADR 0017 and ADR 0018, and 2026-12-08 by ADR 0021 (the first page is the desk), ADR 0022 (the only inbox) and ADR 0026 (looks, not verdicts). Builds on ADR 0001 and ADR 0005.

## Decision

What a person must see before it counts as done, in every project, and their verdict, is kept in lightbox only. Screenshots go only to lightbox; no other tool keeps or mirrors them.

- Acceptance does not hold a landing: land first, look after; needs change becomes an issue (ADR 0001). An agent that must wait runs `lightbox review`.
- Looked at means judged: a submitted verdict on that version. Opening a page is not; there is no read state.
- An image waits while its latest version has no verdict: one newer than its baseline (`view::baseline`), or one with none. Needs change waits for the next version. Its latest version is the latest one a landed batch saw (ADR 0015), in a language chosen (ADR 0012).
- Counted per image, so a project's newer batches fold over older ones.
- One press on a card passes all of it without a comment, in one press; never a whole project (ADR 0018).
- One reviewer, the owner; no assigning.
- Pictures first. Showing an agent's use of a CLI (transcript, recording), and viewing from a phone or by the team (tailnet and authentication, its own ADR), are not decided.
- `serve`'s first page is the inbox, from the one query `lightbox inbox` answers, and the only one: what waits in every project is judged there (ADR 0021, ADR 0022). Every project's pages are a link from it.
- lightbox sends no notice: factorium reads `lightbox inbox` and pushes through its one channel.

## Why

The owner, control session, 2026-12-06: 「我需要这样一个工具，它能提醒我记录需要跟进哪些事情。需要去确认和检查的一些事情。它是包含所有项目。」「很多东西是必须要人去确认一遍的。比如说做的系统的画面。比如说，一个 CLI 工具在和 AI 交流使用它的体验。」 Their store, by `lightbox db export` (batches per project through `batch_images` and `images`; reviews with `submitted_at`; comments; verdicts): 81 batches that morning (rollmind 43, imealagent 31, lightbox 7), 85 that evening (45, 31, 9), the first 2026-12-05 14:42 UTC, 3 reviews submitted, no comment, no verdict. Pictures came often; nothing said what was new.

A factorium check or a tool of its own would give the fact two homes. The visual-regression service beside lightbox was dropped, not mirrored: 「是的，都改用 lightbox。」「不用做镜像，直接删掉，不用了。」 Undo: deploy it again and give lightbox a sync.

The backlog was first "not cleared or marked in bulk"; the owner agreed to a press per card, 2026-12-07 (ADR 0018).

The first page, the owner's tech lead, 2026-12-06: Felix opens lightbox to see what waits for him; every project's pages stay one link away. Undo: the first page lists the projects again, the inbox at a path of its own.
