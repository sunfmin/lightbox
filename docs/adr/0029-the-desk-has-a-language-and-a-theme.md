# 0029. The desk itself has a language and a theme

Status: accepted, 2026-12-09. Beside ADR 0012 and ADR 0025, which choose the pictures and never the desk.

## Decision

- Two switches under the project's name: English or 中文, and System, Light or Dark. One value of each, for every project, kept in the store's row of `settings` and written by `lightbox face`. Before any choice, English and the system's theme, as it was.
- They are apart from the pictures' switches at the top right: a person may read a Chinese desk in the dark and look at light English pictures.
- The desk's own words follow the language: what it calls things, its times, the receipt. What a person or an agent wrote stays as written, and so do a command's refusals, the view under `/api` and the issue filed: agents read those.
- The code writes the words in English, and `crates/lightbox/src/web/zh.json` has the Chinese of each by its English, for the Rust and the scripts alike. A test fails on a word said with no Chinese, and on a Chinese no code says.
- A colour's light and dark values are one token, `light-dark()`: the theme only sets the page's `color-scheme`.

## Why

The owner, marking the top of the desk's list in a review, 2026-12-09: 「这个桌面要支持语言的切换（中文和英文），以及深浅的主题。」

The store over the browser's own storage, as ADR 0012 has it: one reviewer, several browsers. Under the project's name, where they marked it, and so that the two switches of light and dark do not stand side by side.

System stays a choice: the desk followed it until now, and a person who tries Dark must find the way back.

Keys in English over invented ones: the code still reads as the page does, and English needs no catalogue.

Undo: `lightbox face --language en --theme system`.
