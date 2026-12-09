# 0029. The desk has a theme of its own, switched beside the project's name

Status: accepted, 2026-12-09. Amends ADR 0025, whose switches stay the pictures' alone.

## Decision

- A button beside the project switcher turns the whole desk light or dark: a sun in the dark, a moon in the light, its title saying which. It is pressed without loading the page again, so nothing being written or looked at moves.
- The theme is `system`, `light` or `dark`, in the store's row of `settings`, written by `lightbox display --theme`. Until the person presses, `system`: the desk follows the system's appearance, as before. The button writes only `light` or `dark`, the other of what is on the screen; `lightbox display --theme system` follows the system again.
- It never changes which pictures are shown, nor do the pictures' Light and Dark change it.
- Each colour token of page.css holds both its values, `light-dark(…)`; the theme only sets the page's `color-scheme`.

## Why

The owner, review of the switcher's picture, 2026-12-09: 「好像画面上没有能切换页面 dark 和 light 的按钮，现在显示的都是 dark 的。现在显示的都是 dark 的。就是整个 lightbox 桌面的 theme。」 Their system is dark, so the desk always was, and Light at its top changed only the pictures.

Apart from the pictures' switch, not one for both, as ADR 0025 has it: a dark picture can then be looked at on a light desk. At the left, away from that switch, and where they drew the comment. In the store, not the browser, as the languages are (ADR 0012).

Undo: take the button away and leave `theme` unread; the desk follows the system.
