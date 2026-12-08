# 0028. The desk is the only page

Status: accepted, 2026-12-08. Amends ADR 0001, 0004, 0005, 0007, 0009, 0010, 0011, 0012, 0013, 0014, 0016, 0019, 0020, 0021, 0022, 0025 and 0026, where they name another page.

## Decision

`serve` has one page, the desk. The lists of projects and of batches, a batch's, a project's flows and deleted, an image's history, the comparison with its overlay and a review's own page are gone. Their addresses answer 404: none leads on.

- **Deleted** (ADR 0016) and **Judged**, the text items decided (ADR 0013), are folded in the project's list, each with its count, left out when there is none. They are read once unfolded, and count nowhere. What was deleted opens in the picture's place, with when it went.
- **One batch** is the desk narrowed, `/?batch=<n>`, landed or not: the cards and clashes of what it made new or changed, the unchanged when asked for, each picture beside the version it was measured against (ADR 0006), since what an agent asks about is its own change. Who asks, and the way to the whole project, stay over it.
- While an agent waits on that batch (ADR 0005), each picture takes a verdict, and "Submit review" sends what is written of that batch, with a summary, and nothing of the rest of the project. `review`, `open --batch` and the list's awaited line lead there.
- A look at a batch is not counted: alignment (ADR 0026) is of what landed. Nor does it move the place the person left the project at.
- **The receipt** lies over the desk after a submit, and from an undelivered review in the list.
- Under `/api` are the desk's view and what it reads once a thing on it is opened; nothing else.
- `lightbox inbox` counts by alignment, text items and awaited reviews only: no picture waits for a verdict.
- The app's own flows are four: look through a project, say what should change and see it done, answer an agent that waits, agree on a text.

## Why

The owner, control session, 2026-12-08: 「现在用户用的画面其实就一个。我们最新的画面，其他的画面用处不是很大。我们最新设计的这个整体画面，应该保留一个项目最全的内容。」 To the design: 「按推荐 但是那些旧链接不用兼容，直接删掉就好了。对比页不同像素的叠加图，这个东西没什么用。按住 H 看旧图已经够了。」 One way of looking, no wall of every flow and no view without the list: 「布局只选 A。整面墙，我觉得又加一种方式，有点费脑子。」

The flows followed the pages, not what a person comes for: 「我们这个项目里面为什么有 follow a flow 和 wait my judge 这两个东西？」

One change, not one a page: 「这些东西不能一气呵成地做完吗？」

Undo: revert the change that brought this ADR; the store is as it was.
