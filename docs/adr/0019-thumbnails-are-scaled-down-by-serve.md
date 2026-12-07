# 0019. Thumbnails are scaled down by `serve`

Status: accepted, 2026-12-07.

## Decision

- `serve` answers a version's picture scaled down to one of a few fixed widths (`lightbox_core::thumbnail::WIDTHS`), its ratio kept, never enlarged; any other width is refused. The whole bytes stay at `/blobs/<sha256>`.
- A card, a strip, a grid and a crop show the least width that is sharp on a 2x screen in the widest box the page gives it; where only the whole picture is, the whole. A comparison, its overlay and its actual size always show the whole picture: what is judged is what was rendered.
- An overlay is drawn while it is near the window and let go past it, its place kept.
- What is scaled down is a cache, `thumbnails/` beside the store: drawn when first asked for, in no table, deleted at any time and drawn again. A change to how it is drawn gives the directory another name.
- It is a PNG in the picture's own colour space, so a thumbnail's colours and edges are the picture's. An animation's is its first frame. A picture that cannot be decoded is served whole.
- The decoder is the `image` crate, with the four formats `lightbox add` takes and nothing else, in the effect crate alone: the client build has none of it.

## Why

A page showed each picture whole, scaled down by the browser: in the owner's store most are a phone's full resolution, and an inbox page of them crashed headless Chromium. What crashed it was the clashes' overlays, each drawn at once from two whole pictures and held: scrolled on 2026-12-07, its renderer grew by some 65 MB an overlay and died near 3 GB, and stayed at 700 MB with none drawn.

`agent-cli help crates` asks for few dependencies, a small format's reader owned in a pure crate, and other systems reached by their CLIs. Four image formats' decompression is not small, so only their headers are read in the core; no one CLI scales a picture on macOS, Linux and Windows, and one process per thumbnail is slow. The `image` crate is Rust throughout, so every platform still cross-builds.

A fixed set bounds the cache, and one derived from a picture's content never goes stale.

Undo: the pages show `/blobs/<sha256>` again, and `thumbnails/` is deleted.
