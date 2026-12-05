# lightbox

`lightbox` keeps the screenshots AI agents render, every version of each, for a person to review in their browser and hand feedback back to the agents. Its first reader is an AI agent. Its design is ADR 0001.

## Install

```sh
brew install sunfmin/tap/lightbox
```

## Use

`lightbox --help` is the manual, and its only copy: it lists every command, and `lightbox <command> --help` says what one reads, writes and answers. Every command answers one JSON object on stdout; `lightbox doctor` says whether this machine can run it.

What it is built to do besides:

- `lightbox add <file|dir…>` records a render's images as one batch, each image known by its repo's origin and its path there, a new version only when its content changed.
- It keeps what it records in a database of its own, which `lightbox db export` writes out, and each version's bytes once, by their sha256, in `blobs/` beside it.
- `lightbox serve` serves its commands to clients; its client build, `--no-default-features --features remote`, keeps no store.

An agent that works with the tool is sent to its help by [the skill](skills/lightbox/SKILL.md).

## Develop

`./gate.sh` is the definition of "may land": the same for a person and for factorium. How the tool is built is `agent-cli --help`.
