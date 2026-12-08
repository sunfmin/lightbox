# 0026. The desk shows one project, by alignment, and nothing is passed

Status: accepted, 2026-12-08; amended the same day by ADR 0028 (the deleted and one batch on the desk; a look at a batch counts none). Supersedes ADR 0018. Amends ADR 0006, 0011, 0017, 0020, 0021, 0022.

## Decision

- **One project** is listed. Its name opens a switcher of all, each with what is new: awaited reviews, text items, comments acted on, changes; not what was never looked at.
- **A look**: a picture open large on the desk, its window in front, for 2 seconds (`LOOK`). Within 30 minutes (`SAME_LOOK`) of the last counted it is not counted, but its version is the one last looked at.
- **Alignment** (对齐度) is worked out, never set. With n the looks since the last comment or needs change was done: commented, while one is not done and landed; never looked at, n is 0; looked at, 1 or 2; aligned, 3 or more, until it differs visibly (ADR 0020) from the version last looked at. One more look aligns it again.
- **The baseline** there is the version last looked at, else the one before, or one the person chooses; a look does not change it while the picture is open. Versions, and what was said of them, are beside the picture.
- **The list**: awaited and undelivered reviews, text items, then every card by group: acted on, changed, never looked at, looked at, aligned; then the deleted and the clashes. Side states and undrawn steps hold no card back.
- **Nothing is passed**: verdicts are only for a batch an agent waits on (ADR 0005) and text items. Stored ones stay. A review that only passes files no issue.

## An agent's look

`navigator.webdriver` sends none. In Orca's browser (1.4.295, measured), which the owner and agents share, that is false and every tab `visible`. Focus tells them apart: a tab an agent opens, reveals, pictures, scrolls or sends a key has none. A click gives it, for good: an agent that clicks cannot be told from a person, and adds at most one look a picture in half an hour.

## Why

The owner, control session, 2026-12-08, after the words in ADR 0025 (a pass is hard to judge, count the looks): 「他默认没什么反应，但是他看过很多遍，又没什么修改意见，那基本上就是过了。」 「只显示一个项目的内容。」 「对比页不同像素的叠加图，这个东西没什么用。按住 H 看旧图已经够了。」 「布局只选 A。整面墙，我觉得又加一种方式，有点费脑子。」 To the rules, one by one: 「都按推荐。」

Not "maturity", which reads as how good a screen is; levels, not a score: a level says what to do next. The 2 seconds and 30 minutes are the tech lead's estimates, accepted by the owner, to be tuned with use.

Undo: change `alignment::aligned` and `desk::group`; the looks may go unread.
