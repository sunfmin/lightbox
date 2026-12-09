# 0031. The desk has a language of its own, switched beside the project's name

Status: accepted, 2026-12-09. Beside ADR 0030, the desk's theme; ADR 0012's languages stay the pictures' alone.

## Decision

- A button beside the theme's turns the desk's own words to Chinese or back to English, named by the language it turns to, in that language: 中文, English. The page is loaded again at the step open.
- The language is `en` or `zh`, one for every project, in the store's row of `settings`, written by `lightbox display --language`. English until the person chooses.
- It never changes which pictures are shown: a Chinese desk may show English pictures.
- The desk's own words follow it: what it calls things, its times, the receipt. What a person or an agent wrote stays as written, and so do a command's refusals, the view under `/api` and the issue filed: agents read those.
- The code writes the words in English, and `crates/lightbox/src/web/zh.json` has the Chinese of each by its English, for the Rust and the scripts alike. A test fails on a word said with no Chinese, and on a Chinese no code says.

## Why

The owner, marking the top of the desk's list in a review, 2026-12-09: 「这个桌面要支持语言的切换（中文和英文），以及深浅的主题。」 ADR 0030 landed the theme the same day, from another comment; the language joins it, its button and its command, rather than a second home for how the desk looks.

Keys in English over invented ones: the code still reads as the page does, and English needs no catalogue.

Undo: `lightbox display --language en`; for good, take the button away and leave `desk_language` unread.
