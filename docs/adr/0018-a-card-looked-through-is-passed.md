# 0018. A card looked through is passed in one press

Status: superseded 2026-12-08 by ADR 0026. Accepted 2026-12-07; amended 2026-12-08 by ADR 0021 (the button is "Pass this flow", "Pass this screen", "Pass these pictures") and ADR 0025 (only in the width and the appearance chosen). Amends ADR 0011 and ADR 0001.

## Decision

- "Looked through", on each card (ADR 0017), passes at once every picture counted on the card that no review judged: steps, folded states, variants, and the languages not chosen.
- It passes the versions the page showed; one added since waits.
- A picture commented on, or judged needs change, in the review being written is not passed: it is submitted from there as needs change, and the card stays for it.
- Only the press counts: opening a card or a page judges nothing. No button passes a whole project.
- Undo takes back exactly what the press passed (`lightbox undo`). The review stays, empty, so its number is never another's.
- A review that only passes, with no summary, files no issue, whichever page it came from: it has nothing to act on, neither delivered nor undelivered. One an agent waits on still goes to it (ADR 0005).

## Why

ADR 0011 asked a verdict on every picture. In the owner's store on 2026-12-07, 3022 images waited and 1 had ever been judged. Asked that day, in the control session, whether going through a flow and pressing one button should pass everything in it without a comment, folded states and other languages too, the owner agreed: 「其余都按推荐」.

An issue for passes alone would give an agent nothing to do.

Undo: remove the button; the passes given stand as any verdict.
