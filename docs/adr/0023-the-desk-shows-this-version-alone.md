# 0023. The desk shows this version alone

Status: accepted, 2026-12-08; amended the same day by ADR 0024 (a picture's height). Amends ADR 0021 (the picture, and its key B).

## Decision

- The desk shows a changed picture's latest version alone, as wide as fits, its change outlined. Its baseline is seen in its place while H is held.
- "Side by side" (B) is a mode: pressed, the baseline lies beside each changed picture until it is pressed again. The browser keeps the choice, across cards and reloads; one that never chose has it off.
- A clash is two pictures at one path, neither the other's before (ADR 0010): both are always shown, and its card has no such button.

## Why

The owner, commenting on the desk's picture of a small change, 2026-12-08: 「有时候我觉得左右对比意义不是很大，既然按 H 可以切换的话。那么要么有个模式。点一下可以左右对比。默认的话只显示最新的。然后那个模式可以记住。」

The choice is kept under a name of its own, not the one the button that hid the baseline wrote: there, "shown" was the default come back to, not a mode chosen.

Undo: the mode is on in a browser that never chose.
