# lightbox

`lightbox` keeps the screenshots AI agents render, every version of each, for a person to review in their browser and hand feedback back to the agents. Its first reader is an AI agent. Its design is ADR 0001.

## Install

```sh
brew install sunfmin/tap/lightbox
```

## Use

`lightbox --help` is the manual, and its only copy: it lists every command, and `lightbox <command> --help` says what one reads, writes and answers. Every command answers one JSON object on stdout; `lightbox doctor` says whether this machine can run it.

What it is built to do besides:

- `lightbox add <file|dir…>` records a render's images as one batch, each image known by its repo's origin and its path there, a new version only when its content differs from the version its own code descends from, never another branch's. A manifest beside the images, which the render test writes, says each picture's screen, state, variants, scale, and the batch's page groups by them (ADR 0007). A picture of another variant set than the version it is measured against is a `clash`, not a change (ADR 0010).
- A flow file at the repo's root, lightbox.flows.json, declares the app's flows, each an ordered list of those screen states; the batch's page opens with one strip per flow, and each project has a page of every flow's latest pictures (ADR 0009).
- It keeps its records in a database `lightbox db export` writes out, each version's bytes once, by sha256, in `blobs/` beside it.
- `lightbox serve` listens on loopback only, at `DEV_PORT_BASE` plus 95 unless `--port` says: in a browser it shows every project's batches, by default only the images new or changed in each, every version of an image, and a version beside its baseline, overlaid with the pixels that differ; to clients it serves the commands. Its client build, `--no-default-features --features remote`, keeps no store.
- On those pages the person comments on a point or a region of an image, gives each image a verdict, pass or needs change, and submits the review with a summary; a pass makes that version the image's baseline. Each review becomes one factorium issue on the checkout of its project's origin, which only points at `lightbox feedback`; one factorium refuses as a maybe duplicate of workers' issues is filed again naming each distinct; one it cannot be is shown undelivered, with why, and `lightbox deliver <review>` (a button beside it) delivers it again.
- `lightbox review <file|dir…>` adds a batch, opens its page, waits until the person submits its review, and prints its feedback; past `--timeout` it exits with its own code.
- `lightbox feedback [<review>]` prints the comments and review summaries no agent has read yet, and marks them read; `lightbox done` marks each done with a note, which the person sees on the image's next version.
- `lightbox inbox` answers per project what waits for the person's verdict, pictures and `lightbox add-text`'s expectations (ADR 0013): `serve`'s first page (ADR 0011). Only landed pictures wait (ADR 0014).
- `lightbox languages zh en` chooses the languages the pages show, the others folded and not waiting (ADR 0012).
- `lightbox install` keeps `serve` running as the LaunchAgent `orca-studio.lightbox` (`--off` removes it), restarted on its own when an upgrade replaces its binary (ADR 0008), and `lightbox open` shows its pages in Orca, else answers their address.

An agent that works with the tool learns from [the skill](skills/lightbox/SKILL.md) when to `add` and go on, when to `review` and wait, and how to act on feedback and mark it `done`.

## Develop

`./gate.sh` is the definition of "may land": the same for a person and for factorium. How the tool is built is `agent-cli --help`. The pages' look is [docs/design.md](docs/design.md); `uv run pictures/pictures.py` pictures every page of a fixture store, narrow and wide, light and dark, into `pictures/out` and adds them to the `lightbox` on the PATH as one batch, outside the gate: run it on a committed worktree, which it requires, so the batch lands with your commit and reaches the inbox; `uv run pictures/annotate.py` tests drawing a box and commenting on the comparison page in the same browser.
