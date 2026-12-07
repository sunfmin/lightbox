# 0017. The inbox is one card per flow

Status: accepted, 2026-12-07; amended 2026-12-08 by ADR 0021 (on the first page a card opens in the desk, not in place). Amends ADR 0011's project inbox page.

## Decision

A project's inbox page shows what waits by flow, as cards, not one picture after another.

- One card per flow with a state waiting, in the flow file's order: one picture, the flow's name and description, its number of steps and how many are new or changed. The picture is the first step changed against a version the person passed, or new beside passed ones; else the first step.
- A state no step is lies under the first step on its screen of the first flow with one; a screen in no flow is a card of its own, after the flows; pictures no manifest named are a card per folder, last. Each state is on exactly one card, and counted there only. Clashes (ADR 0010), text items (ADR 0013) and awaited reviews keep their own places.
- Opened in place, a card is the flow's strip, the batch page's: each step numbered, its name and new or changed above its picture, its description under it; the states under a step fold behind a count, opening as a row of their own. Variants fold behind a state's picture as on a batch's page.
- A picture opens its comparison, where it is commented on; its verdict is given on the card, or the whole card's at once, "Looked through" (ADR 0018).
- `lightbox inbox` answers each project's `cards` and `clashes`, dealt by the same function as the page; the first page shows cards, not images.

## Why

The owner, control session, 2026-12-07: 「inbox 里的内容也要按着流程显示。每个流程只显示一张图，其他的状态要点击之后才展开。展开的图要怎么设计一下要能很清晰地看到是什么状态，是什么图。」 Their store that day, `zh` chosen: 1993 images waiting, 77 cards (rollmind 19, chessmirror 16, asics-qortex-internal-history 16, imealagent 12, lightbox 6, bizkernel 5, mealagent 3), and 373 rollmind clashes apart.

Undo: the page lists each image waiting again, as `"images"`.
