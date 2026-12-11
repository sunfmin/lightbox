# 0012. The pages show the languages the person chose

Status: accepted, 2026-12-07; amended the same day, a picture folded does not wait, and 2026-12-08 by ADR 0022 (chosen on the desk too), ADR 0025 (the width and the appearance, chosen before them) and ADR 0028 (the desk is the only page). Amends ADR 0007's one representative per state, ADR 0009's one variant per flow, and ADR 0011's inbox.

## Decision

The person chooses the languages they read the pages in, one or several, for every project; the pictures in the others fold behind a button, closed until pressed. With none chosen every language is shown, as before.

- A picture's language is its variant's dimension `language` (ADR 0007), a tag; a chosen one holds its narrower ones, `zh` both `zh-Hans` and `zh-Hant`. A picture that names none always shows.
- A screen state, and a flow's step, shows one picture in each language chosen, side by side, a flow's in the variant common to its steps in that language. A state in none of them still shows one: a state never goes missing from its page.
- Only the languages chosen wait (ADR 0011): an image in a language not chosen does not, and `lightbox inbox` and the desk leave it out. A screen state drawn in none of the chosen still waits, by one picture, its first by variant.
- Clashes never fold (ADR 0010), nor do pictures no manifest names. A state whose picture in a language chosen is a clash, shown apart, is drawn in that language: no picture in another stands in its place on its card (2026-12-11, the owner on rollmind's Arabic pictures: 「我选的是中文，但是现在给我显示很多阿拉伯文的画面」).
- The choice is the store's, its one row of `settings`, written by `lightbox languages`, which the desk's own form posts; it offers the open project's.

## Why

The owner, review of the pages, 2026-12-07: 「就是所有的语言都一并显示出来。有时候几十种语言太多了。语言只显示用户设定的语言。可以是一起显示一种，或者两种，或者 N 种。比如说我会设置显示中文和英文。其他语言的界面。会显示在一个按钮，点开之后才显示，默认折叠。」

Folded pictures stopped waiting, the owner, control session, 2026-12-07: 「inbox 的内容简直是太多了」, agreeing to this rule (「其余都按推荐」). They had chosen `zh` alone, and rollmind still had 746 images waiting in `ar`. Measured with `lightbox inbox | jq -c '[.inbox[] | {(.project): (.pending | add)}] | add'` on a copy of their store: rollmind 2087 before, 1341 after, the 746 gone.

The store over the browser's own storage: there is one reviewer (ADR 0011), who opens the pages in more than one browser, and the page's JSON under `/api` then shows what the page does (ADR 0004). Undo: `lightbox languages --every`.
