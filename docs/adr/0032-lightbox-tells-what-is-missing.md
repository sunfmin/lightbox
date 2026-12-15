# 0032. lightbox tells what is missing of a project

Status: accepted, 2026-12-09; amended 2026-12-16, with no language chosen the one a flow file declares stands. Builds on ADR 0007, 0009, 0012 and 0016; keeps ADR 0011's rule that acceptance holds no landing.

## Decision

An agent works a product's flows out from the product, by `lightbox help flows`. lightbox finds only the gaps it can compute: it guesses no flow and calls no model.

- The gaps are worked out in one place, `lightbox_core::gap`, from the project's landed pictures (ADR 0015) and what its repo declares: unnamed pictures, a variant in a name, no flow file, a screen in no flow, a step without a picture, labels in another language, a bad excuse. What the tests no longer draw (ADR 0016) counts for none; nor does an unnamed file given alone once.
- A name looks like a variant when it holds a word for a language, an appearance, a size or a text size, and the project's pictures differ by it: by their variants, or by names alike but for such words.
- `add` answers the gaps as they are once its batch lands; `next --all` answers those of what landed as tasks, for factorium's idle runs. One kind of gap is one task. Neither holds a landing.
- Labels are wanted in the first language of `lightbox languages`, English with none chosen; a chosen `zh` is met by `zh-Hans`. With none chosen, a flow file that declares a `language` is no gap, whichever it is. The flow file's `language` says the one they are in. `screen` and `state` stay the code's own names.
- An excuse, with its reason, closes a screen in no flow or a name that only looks like a variant. Excuses are kept in the app's repo, in lightbox.excuses.json beside the flow file. One without a reason, or of what is gone, is a gap. A screen a user reaches is never excused.
- A step without a picture gets a screenshot test; it is removed only when the product has no such step.

## Why

The owner, control session, 2026-12-09: 「Lightbox 的帮助给 AI 的指导，能让 AI 把工作流、各种图片什么的捋出来吗？」 It could not: the help gave the files' shapes, and nothing told of a gap. Of the labels: 「用用户设置查看的第一个语言……如果都没有的话，用英文」.

The languages are chosen on each host, the labels are in the repo its hosts share. A host with none chosen that asked for English undid, each night, what one with `zh` chosen had asked for: rollmind's 17 flows were rewritten four times in a week. Two hosts that chose different languages still disagree.

A file of its own for the excuses, not the flow file: trot-cli writes the flow file in some repos and refuses a hand edit.

One task for each kind, not for each name: eight languages named as states are one renderer's doing. A task's summary names the screens, so a screen that comes later makes another task.

The words are a fixed list, so a name may look like a variant and be none; the excuse is for those.

Undo: leave `next --all` out of the tasks lines, and `gaps` unread.
