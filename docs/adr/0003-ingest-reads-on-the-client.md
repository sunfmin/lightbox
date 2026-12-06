# 0003. `add` reads the repo where it runs; the store decides

Status: accepted, 2026-12-05.

## Decision

`lightbox add` reads its paths and asks `git` (root, `origin`, branch, commit, and the commits HEAD descends from, for ADR 0006) in the binary, on the machine it runs on, and sends the images with that to `handle` as one `Batch`: each image an `agent_cli_runtime::File`, a multipart part `image` when served. `handle` hashes each image, reads its size, and in one write transaction reads the version each image is measured against, lets the core decide new, changed or unchanged, writes each new version's blob, then commits the rows.

- One batch is one worktree: images from two worktrees in one call are refused (`many_worktrees`), since the batch records one worktree, branch and commit.
- Images are sha256-hashed in the effect crate with the `sha2` crate, the hash the runtime itself uses; hashing decides nothing.
- Width and height are read from the header (PNG, JPEG, WebP, GIF) in `lightbox-core`, where Flux checks the reader: the formats' headers are small, and a decoder crate is more than lightbox needs.
- Blobs are files `blobs/<sha256>` beside the store's file, written under a dot name and renamed, so none is there in part; a row never points at a missing blob, while a blob no row points at (a write that failed after it) is allowed until a gc exists.
- The skeleton's sample table `entry` is dropped by a migration step of its own, appended: steps are only ever appended.

## Why

A served `add` must hash and store on the server, but only the client sees the files and their repo. Reading on the client and deciding in `handle` keeps one path for a local run and a served one, which the gate runs both ways.
