# 0029. A commit says what changed in a picture

Status: accepted, 2026-12-09; amended the same day by ADR 0032 (the language of a text). Builds on ADR 0006 and 0020; keeps ADR 0011's rule that acceptance holds no landing.

## Decision

- An agent describes a change of a screen in its commit, a trailer `Screen-Change: <of>: <text>`, `<of>` a screen state, a screen or a path. One text serves every variant of a state. A new text is in the language a flow's labels are wanted in (ADR 0032); those already committed stay.
- `add` reads the trailers of the commits its HEAD descends from. A changed version keeps those the batch it is measured against did not come after, so a text is of one change, never of the next. A version no commit described takes its text from the first later batch that has one: the agent may draw first and commit after.
- `add` names under `undescribed` each state that changed visibly and has no text, in every batch that draws it, until a commit describes it. New pictures, clashes and versions stored before need none.
- `add` keeps the pictures all the same and exits 0. What forces the text is a repo's gate failing on `undescribed`: the landing goes back to the agent that made the change.
- The desk shows the texts over the picture: of every version from the one it is compared with to the one shown. With none it says that no agent said what changed. It never makes one up from the pixels or a commit's subject.

## Why

The owner, marking the place over a changed picture on the desk, 2026-12-09: 「我们能强制 AI 在这个上面给一些人能懂的描述性文字。来描述这次和上次的改动 吗」

Nearly every batch is added by a gate, many on a merge commit once the agent has gone: a flag or a command of lightbox has nobody to give it then, and a commit message travels with the change and merges without conflict. Refusing the batch would lose the pictures: the gates that add them print a refusal and go on.

The text proves only that something was said, not that it is true or good: the person still looks.

A missing text is not a missing acceptance: it is the agent's work left undone, so a gate may hold a landing for it.

Undo: gates stop reading `undescribed`, and the desk drops the strip; the texts stay in git.
