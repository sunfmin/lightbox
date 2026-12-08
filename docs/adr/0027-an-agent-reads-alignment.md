# 0027. An agent reads a picture's alignment, and is told when it changed an aligned one

Status: accepted, 2026-12-08. Builds on ADR 0026; keeps ADR 0011's rule that acceptance holds no landing.

## Decision

- `lightbox alignment`, run in a repo's worktree, answers each picture of its project at its landed version: its level, its looks, whether it changed visibly since the person looked, and what they said of it. Every width, appearance and language, whatever the desk shows: an agent changes them all.
- It marks nothing read. Only `lightbox feedback` does, so a comment still reaches the agent whose task it is.
- `lightbox add` names, under `aligned`, each picture that was aligned and that it changed visibly (ADR 0020): from the version its own code descends from (ADR 0006), so another branch's change is not laid to it, and from the one last looked at, so a picture put back is not named. A clash is no change (ADR 0010).
- Naming refuses nothing and changes no exit code. What an agent does at each level is said in the command's help: an aligned screen is not changed unless the task asks for it; changed as a side effect, the issue says so.
- Both measure the difference before they answer, `add` after its write has let the store go: an answer is read once, and "not measured yet" would name pictures no eye finds changed.
- `add` asks which projects wait for a landing only when it draws a picture looked at often enough to be aligned, and marks no batch landed: a dry run reads as the write does.

## Why

An agent changing a screen could not tell one the owner had looked at many times and agreed with from one they never saw; `lightbox feedback` answers one review, not what was said of a screen.

The owner, control session, 2026-12-08: 「所以我觉着应该统计一下这些画面被人看了多少次。然后人对这个画面修改了多少次之类的。然后对这些画面标记一下它的成熟度。」「他默认没什么反应，但是他看过很多遍，又没什么修改意见，那基本上就是过了。」 Their words in full are in ADR 0025. The rules were put to them one by one: 「按推荐」, 「都按推荐。」

Not a refusal: the owner may want the change, and a picture that changed is listed on the desk either way.

Undo: remove the command and `aligned` from `add`'s answer; nothing is stored for either.
