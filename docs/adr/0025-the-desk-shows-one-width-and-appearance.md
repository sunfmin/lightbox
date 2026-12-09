# 0025. The desk shows one width and one appearance, chosen at its top

Status: accepted, 2026-12-08; amended the same day by ADR 0028 (one batch alone follows them too), and 2026-12-09 by ADR 0029 (the desk's own theme, a button apart). Amends ADR 0012 (what waits), ADR 0018 (what a press passes) and ADR 0021 (the variants beside a picture, and which cards are laid).

## Decision

- Two switches at the top of the desk, beside the languages: Wide or Narrow, Light or Dark. One value of each, for every project, kept in the store's row of `settings` and written by `lightbox display`. Before any choice, wide and light, whatever the system's appearance.
- They choose the pictures, never the colours of lightbox's own page. The desk and `lightbox inbox` follow them.
- A picture's are its variant's dimensions `width` (`wide`, `narrow`) and `appearance` (`light`, `dark`). One that does not name a dimension, or names another value, is shown whatever is chosen.
- A state with no picture in what is chosen shows those nearest to it, the width kept before the appearance, marked "Only in dark": a state never goes missing. A state's clashes (ADR 0010) are weighed apart.
- A picture not shown does not wait, and no press passes it: it waits once it is chosen. The languages are weighed after, among what is shown, and keep ADR 0018's rule.
- "Also drawn in" names neither dimension, and is there only for other variants.
- Switching stays on the card, step and state: the card an address names is laid though nothing on it waits, as a card passed.

## Why

The owner, control session, 2026-12-08: 「这个整体的，比如说是看宽窄的画面，还是看暗的和亮的我觉得应该放到最顶部的一个设置的切换。比如说，默认的话，我就只会优先去看宽的设计，以及亮自己喜好的这种模式。用户点击切换了之后，才会把它记住，然后下次只看手机版之类的。而不是下面每点一个画面在左下角挨个切换。」

It is the first part of a change that ends the press itself: 「我去看的时候不会去点这个页面，这个页面过不过，这个判断很难去下。因为你今天过了，明天一看可能又不过了。所以我觉着应该统计一下这些画面被人看了多少次。然后人对这个画面修改了多少次之类的。然后对这些画面标记一下它的成熟度。」「他默认没什么反应，但是他看过很多遍，又没什么修改意见，那基本上就是过了。所以通过这个流程要改。」 The rules above were put to them one by one: 「按推荐」, 「都按推荐。」

One value of each, not several as the languages: they asked to see one at a time. On a copy of their store the desk went from 1378 pictures to 1068, its 811 states all there, lightbox's own from 264 to 66.

Undo: the desk shows every width and appearance again; the two columns of `settings` go unread.
