# 0024. A tall picture scrolls on the desk

Status: accepted, 2026-12-08. Amends ADR 0021 and ADR 0023 (how large the picture is).

## Decision

The desk scales a picture down to the width it has, never to the window's height, and never draws it larger than its points. What does not fit is scrolled to: the area with the picture and what is said of it scrolls as one; on a phone, the page does. It holds for every picture, two side by side too.

Drawn again (the first comment brings the review column, the window is resized), a picture stays scrolled where it was; another picture starts at its top.

## Why

The owner, on a page 390 wide and 2409 tall, which the window's height made a sliver: 「我觉得不应该限制高度，应该整个区域有滚动条，然后整个宽度显示出来吧。」

No threshold for "too tall": the owner asked for no limit, and with one, two steps of a flow would be drawn at different scales. The cost: a phone's screen no longer fits a laptop's window whole, and a change low in it is scrolled to.

Undo: the desk's `picture` fits the room's height again.
