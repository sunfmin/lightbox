# 0016. What the tests no longer draw is deleted

Status: accepted, 2026-12-07; amended 2026-12-08 by ADR 0028 (listed on the desk, not a page of its own), and 2026-12-11 (a directory retired by `add --empty`). Amends ADR 0015's inbox and ADR 0009's flows page.

## Decision

What a project's tests no longer draw leaves the inbox and its cards for a fold of the desk's list, Deleted (`lightbox deleted` for agents), where nothing asks for a look.

- `add` given a directory gives a whole run of it: the batch records the directory and speaks for every picture known under it. One absent from a landed batch (ADR 0015) is deleted as of that batch. A file given alone, and a run that says `--partial`, delete nothing; nor does a batch of another directory.
- A batch deletes only what its code had seen: the batch that last drew the picture is one its own comes after by ADR 0006's ancestry, recorded as it is added. A run at an older commit, or of a branch begun before the picture, lacks it without having dropped it.
- A flow, known by its name, or a step, by its flow and screen state, is deleted when a later landed flow file lacks it, by the same ancestry. A repo without the file declares nothing, so deletes none.
- Deleted is read from the batches each time, never kept: drawn again by a landed batch, a picture is back with its history and verdicts. Nothing leaves the store.
- A directory no run draws any more, its suite moved or dropped, is retired by a batch that says it is empty, `add --empty <dir>`: it holds no picture and speaks for the directory whole, so once it lands every picture known under it is deleted.
- Batches stored before recorded no directory. One speaks for the deepest directory that holds its pictures, never the root, when its submitter drew the very same pictures again later and no later batch drew one known there that it lacks. The others speak for none.

## Why

The owner, control-center session, 2026-12-07: 「测试不在画的流程直接 lightbox 多一个已删除的列表。」 In their store that day 500 of rollmind's waiting images were last drawn in batches 27 and 28, and no full run since drew them; imealagent had 30 such.

The ancestry is there because batches do not come in their commits' order: that day bizkernel's batch 135 ran at a commit older than 134's.

Measured on a copy of that store with `lightbox inbox` and `zh` chosen: rollmind 1341 waiting before, 841 after, its 500 deleted; imealagent 121 and 91, its 30 deleted; the five other projects as they were.

The owner, 2026-12-11, of rollmind's Arabic Mac pictures: 「我选的是中文，但是现在给我显示很多阿拉伯文的画面」. `lightbox db export` counted 586 under `App/out/ar/`, a directory no run drew since batch 68, which `add` refused empty (`no_images`).

Undo: leave the deleted pictures in the inbox's query; the recorded directories harm nothing.
