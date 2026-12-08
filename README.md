# lightbox

`lightbox` keeps the screenshots AI agents render, every version of each, for a person to review in their browser and hand feedback back to the agents. Its first reader is an AI agent. Its design is ADR 0001.

## Install

```sh
brew install sunfmin/tap/lightbox
```

## Use

`lightbox --help` is the manual, and its only copy: it lists every command, and `lightbox <command> --help` says what one reads, writes and answers. Every command answers one JSON object on stdout; `lightbox doctor` says whether this machine can run it.

What it does besides:

- `lightbox add <file|dir…>` records a render's images as one batch, each image known by its repo's origin and its path there, a new version only when its content differs from the version its own code descends from, never another branch's. A manifest beside the images, which the render test writes, says each picture's screen, state, variants, scale, and the batch's page groups by them (ADR 0007). A picture of another variant set than the version it is measured against is a `clash`, not a change (ADR 0010).
- A flow file at the repo's root, lightbox.flows.json, declares the app's flows, each an ordered list of those screen states; the batch's page opens with one strip per flow, and each project has a page of every flow's latest pictures (ADR 0009).
- Its records are in a database `lightbox db export` writes, each version's bytes once in `blobs/` beside it.
- `lightbox serve` listens on loopback only, at `DEV_PORT_BASE` plus 95 unless `--port` says: in a browser it shows every project's batches, by default only what is new or changed, every version of an image, and one beside its baseline, overlaid with what differs; to clients it serves the commands. Its client build, `--no-default-features --features remote`, keeps no store.
- On those pages, the desk among them, the person comments on a point or region of an image, gives each a verdict, pass or needs change, and submits the review with a summary; a pass makes that version the image's baseline.
- Each review that does more than pass becomes one factorium issue on the checkout of its project's origin, which only points at `lightbox feedback`; one undelivered says why, and `lightbox deliver <review>` (a button there) delivers it again. A submit opens its receipt: the issue and all the agent reads.
- `lightbox review <file|dir…>` adds a batch, opens its page, waits until the person submits its review, and prints its feedback; past `--timeout` it exits with its own code.
- `lightbox feedback [<review>]` prints the comments and review summaries no agent has read yet, and marks them read; `lightbox done` marks each done with a note, which the person sees on the image's next version.
- `lightbox inbox` answers per project what waits for the person's verdict, pictures and `lightbox add-text`'s expectations (ADR 0013). It is judged on `serve`'s first page, the desk (ADR 0021).
- `lightbox deleted <project>`: what its tests no longer draw (ADR 0016).
- `lightbox languages zh en` chooses the languages shown, the others folded (ADR 0012); `lightbox display`, the width and appearance (ADR 0025).
- `lightbox install` keeps `serve` running as the LaunchAgent `orca-studio.lightbox` (`--off` removes it), restarted on its own when an upgrade replaces its binary (ADR 0008), and `lightbox open` shows its pages in Orca, else answers their address.

An agent learns from [the skill](skills/lightbox/SKILL.md) when to `add` and go on, when to `review` and wait, and how to act on feedback.

## Develop

`./gate.sh` is the definition of "may land": the same for a person and for factorium. How the tool is built is `agent-cli --help`. The pages' look is [docs/design.md](docs/design.md); `uv run pictures/pictures.py` pictures every page of a fixture store, narrow and wide, light and dark, into `pictures/out` and adds them to the `lightbox` on the PATH as one batch, outside the gate; `pictures/{annotate,panel,receipt}.py`, run so too, test the pages. `trot-cli replay`, after `npm ci`, walks their flows (`qa/`), `lightbox.flows.json`'s source.
