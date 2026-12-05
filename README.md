# lightbox

`lightbox` is a command-line tool whose first reader is an AI agent. Say here, in a sentence or two, what it does and for whom.

## Install

```sh
brew install sunfmin/tap/lightbox
```

## Use

`lightbox --help` is the manual, and its only copy: it lists every command, and `lightbox <command> --help` says what one reads, writes and answers. Every command answers one JSON object on stdout; `lightbox doctor` says whether this machine can run it.

What it is built to do besides:

- It keeps what it records in a database of its own, and `lightbox db export` writes it out.
- A command reads another's answer: `lightbox add <text> | lightbox get -`.
- `lightbox serve` serves its commands to clients; its client build, `--no-default-features --features remote`, keeps no store.

An agent that works with the tool is sent to its help by [the skill](skills/lightbox/SKILL.md).

## Develop

`./gate.sh` is the definition of "may land": the same for a person and for factorium. How the tool is built is `agent-cli --help`.
