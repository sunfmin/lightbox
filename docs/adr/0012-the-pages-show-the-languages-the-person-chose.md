# 0012. The pages show the languages the person chose

Status: accepted, 2026-12-07. Amends ADR 0007's one representative per state and ADR 0009's one variant per flow.

## Decision

The person chooses the languages they read the pages in, one or several, for every project; the pictures in the others fold behind a button, closed until pressed. With none chosen every language is shown, as before.

- A picture's language is its variant's dimension `language` (ADR 0007), a tag; a chosen one holds its narrower ones, `zh` both `zh-Hans` and `zh-Hant`. A picture that names none always shows.
- A screen state, and a flow's step, shows one picture in each language chosen, side by side, a flow's in the variant common to its steps in that language. A state in none of them still shows one: a state never goes missing from its page.
- A project's inbox lists the images in the languages chosen, then the others behind one button. They still wait: `lightbox inbox` counts them, since folding is how a page shows a picture, not a verdict on it (ADR 0011).
- Clashes never fold (ADR 0010), nor do pictures no manifest names.
- The choice is the store's, its one row of `settings`, written by `lightbox languages`, which the pages' own form posts.

## Why

The owner, review of the pages, 2026-12-07: 「就是所有的语言都一并显示出来。有时候几十种语言太多了。语言只显示用户设定的语言。可以是一起显示一种，或者两种，或者 N 种。比如说我会设置显示中文和英文。其他语言的界面。会显示在一个按钮，点开之后才显示，默认折叠。」

The store over the browser's own storage: there is one reviewer (ADR 0011), who opens the pages in more than one browser, and the page's JSON under `/api` then shows what the page does (ADR 0004). Undo: `lightbox languages --every`.
