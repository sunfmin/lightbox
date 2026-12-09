# lightbox

`lightbox` keeps the screenshots AI agents render, every version of each, for a person to review in their browser and hand feedback back to the agents. Its first reader is an AI agent. Its design is ADR 0001.

## Install

```sh
brew install sunfmin/tap/lightbox
```

## Use

`lightbox --help` is the manual, and its only copy: it lists every command, and `lightbox <command> --help` says what one reads, writes and answers. Every command answers one JSON object on stdout; `lightbox doctor` says whether this machine can run it.

Besides:

- `lightbox add <file|dir…>` records a render's images as one batch, each known by its repo's origin and path, a new version only when it differs from the one its own code descends from. A manifest beside the images, which the render test writes, says each picture's screen, state, variants, scale, by which the desk lays them out (ADR 0007). A picture of another variant set than the version it is measured against is a `clash`, not a change (ADR 0010).
- A flow file at the repo's root, lightbox.flows.json, declares the app's flows, each an ordered list of those screen states; each is a card on the desk (ADR 0009).
- Its records are in a database `lightbox db export` writes, each version's bytes once in `blobs/` beside it.
- `lightbox serve` listens on loopback only, at `DEV_PORT_BASE` plus 95 unless `--port` says: in a browser it shows the desk, its one page (ADR 0028): a project's pictures, what changed in each and every version of it; to clients it serves the commands. Its client build, `--no-default-features --features remote`, keeps no store.
- There the person comments on a point or region of an image and submits the review with a summary; a verdict only where an agent waits for one.
- Each review that does more than pass becomes one factorium issue on the checkout of its project's origin, which only points at `lightbox feedback`; `lightbox deliver <review>` retries one. A submit opens its receipt: all the agent reads.
- `lightbox review <file|dir…>` adds a batch, opens the desk at it, waits for the person's review and prints its feedback.
- `lightbox feedback [<review>]` prints what no agent has read yet, and marks it read; `lightbox done` marks each done with a note, which the person sees beside the picture.
- `lightbox inbox` answers per project what is there for the person: pictures by their alignment, worked out from looks and comments, and `lightbox add-text`'s expectations (ADR 0013). The desk shows one project at a time (ADR 0026).
- A commit's `Screen-Change:` trailer says what changed in a picture, shown over it; `add` names each changed state without one (ADR 0029).
- `lightbox help flows` teaches how to work them out; `lightbox next --all` answers what is missing as tasks, `add` as `gaps` (ADR 0031).
- `lightbox alignment` tells an agent which pictures the person agrees with; `add` names those it changed (ADR 0027).
- `lightbox deleted <project>`: what its tests no longer draw (ADR 0016).
- `lightbox languages zh en` chooses the languages shown, the others folded (ADR 0012); `lightbox display`, the width and appearance (ADR 0025), and the desk's theme (ADR 0030).
- `lightbox install` keeps `serve` running as the LaunchAgent `orca-studio.lightbox` (`--off` removes it), restarted on its own when an upgrade replaces its binary (ADR 0008), and `lightbox open` shows the desk in Orca, else answers their address.

An agent learns from [the skill](skills/lightbox/SKILL.md) when to `add`, when to `review`, and how to act on feedback.

## Develop

`./gate.sh` is the definition of "may land": the same for a person and for factorium. How the tool is built is `agent-cli --help`. The desk's look is [docs/design.md](docs/design.md); `uv run pictures/pictures.py` pictures the desk of a fixture store, narrow and wide, light and dark, into `pictures/out` and adds them to the `lightbox` on the PATH as one batch, outside the gate; `pictures/{annotate,chosen,panel,receipt}.py`, run so too, test it. `trot-cli replay`, after `npm ci`, walks its flows (`qa/`), `lightbox.flows.json`'s source.
