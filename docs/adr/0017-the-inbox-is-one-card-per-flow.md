# 0017. The inbox is one card per flow

Status: accepted, 2026-12-07; amended 2026-12-08 by ADR 0021 (a card opens in the desk, not in place), ADR 0022 (a project has no inbox page) and ADR 0026 (every card is listed, by alignment). Amends ADR 0011.

## Decision

What waits in a project is shown by flow, as cards, not one picture after another.

- One card per flow with a state waiting, in the flow file's order: one picture, the flow's name and how many of its states are new or changed. With no change measured (ADR 0021), the picture is the first step changed against a version the person passed, or new beside passed ones; else the first step.
- A state no step is lies under the first step on its screen of the first flow with one; a screen in no flow is a card of its own, after the flows; pictures no manifest named are a card per folder, last. Each state is on exactly one card, and counted there only. Clashes (ADR 0010), text items (ADR 0013) and awaited reviews are no cards: the desk lists them apart (ADR 0022).
- Opened, a card is the flow's steps in order, each numbered and named, the states under a step chosen there, and one press passes it all (ADR 0018).
- `lightbox inbox` answers each project's `cards` and `clashes`, dealt by the same function as the desk's.

## Why

The owner, control session, 2026-12-07: 「inbox 里的内容也要按着流程显示。每个流程只显示一张图，其他的状态要点击之后才展开。展开的图要怎么设计一下要能很清晰地看到是什么状态，是什么图。」 Their store that day, `zh` chosen: 1993 images waiting, 77 cards (rollmind 19, chessmirror 16, asics-qortex-internal-history 16, imealagent 12, lightbox 6, bizkernel 5, mealagent 3), and 373 rollmind clashes apart.

Undo: the desk lists each image waiting, not cards.
