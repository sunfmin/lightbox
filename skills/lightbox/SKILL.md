---
name: lightbox
description: Use when asked to design, plan, prototype or change a page or screen of an app or site (layout, navigation, a button, a label), or mock up versions of one, before you propose or build; when a task renders screenshots for a person to review, works out a product's flows or acts on their review; or when a gate's screenshots never reach them. `lightbox alignment` says which screens they agree with; `lightbox add` records screenshots, whose feedback comes back as an issue `review` waits for and `feedback` and `done` read and close; `add-text` adds an expectation.
---

# lightbox

Run `lightbox --help` first: it is the manual, and its only copy. Run `lightbox <command> --help` before a command's first run, and `lightbox doctor` first on a new host. lightbox never takes a screenshot: your render test does, and lightbox takes the image files it wrote.

## Before you change a screen

Run `lightbox alignment --screen <name>` (or give paths) from inside the repo's worktree: how often the person looked at each picture, whether they agree with it, and what they said of it. An `aligned` one is not changed unless your task asks for it; `lightbox alignment --help` says what each level means to you.

## After you render screenshots

Run `lightbox add <out dir>` from inside the repo's worktree, and go on with your task: it does not wait. Commit your change first: the person's desk shows only pictures whose commit landed on the project's proving branch, and a batch from a worktree with changes not committed never does (`lightbox inbox --help`). They look at it in their browser when they choose, with no verdict to give: comments they send join the review issue under way on this repo's checkout, or become one, which says to run `lightbox feedback <review>`. That issue, not your task, is where the feedback is acted on.

Say what changed in the commit that changes a screen: a trailer `Screen-Change: <screen>/<state>: <text>`, which the person reads over the picture, in the language `lightbox add --help` says and in what they see, not in code. When the answer has `undescribed`, you are not done: commit a trailer for each state it names and add again (`lightbox add --help`); a state also under `misplaced` has its line outside the message's last paragraph, where git does not read it: put it in the last paragraph, no blank line before the other trailers.

Give the directory one suite writes, whole: a picture it no longer holds is listed as deleted once the batch lands (`lightbox deleted --help`), so a run that drew only part of the suite adds `--partial`. When a suite moved or was dropped and its directory holds no image or is gone, retire it with `lightbox add --empty <dir>` from that commit.

When the answer has `aligned`, your change visibly altered pictures the person agreed with: if your task did not ask for it, undo it or say so in your issue. It never holds back your landing.

When the answer has `gaps`, close those your change made, as each one's `fix` says: a new screen gets its place in a flow in the same change.

## When you work out a product's flows

Before you write or change `lightbox.flows.json`, or name the screens and states of a render test, read `lightbox help flows`: how to find the flows, what is a screen, a state or a variant, and what may be excused. `lightbox next --all` lists what is missing of the project.

## When you must wait for the person

When your task cannot go on without the person's judgement, run `lightbox review <out dir>` in place of `add`: it opens the desk at that batch for them, waits until they submit, and prints the feedback. Past `--timeout` it exits with a code of its own and the review stays open; `lightbox feedback <review>` prints it once they submit.

## Acting on feedback

`lightbox feedback [<review>]` prints each unread comment, review summary, and judged text item (`texts`) once, and marks them read, so act on what it printed rather than run it again. Each comment names the image's path and version, the `file` that holds that version (look at it first; `lightbox feedback --help` says how), where on it in the image's pixels, and what the person said, beside the image's verdict; each summary is what the person said of the whole review, and a review may have one with no comment.

Deal with each, then run `lightbox done <id> --note "<what you did>"` for a comment, `lightbox done --summary <review> --note "<what you did>"` for a summary, and `lightbox done --text <text> --note "<what you did>"` for a judged text item under `texts`. The person reads each note beside its picture, listed as acted on once your change landed: render again and `lightbox add` the new screenshots.

## The person's commands

`lightbox install` keeps the desk served on this machine, and `lightbox open` shows it (`--batch <id>` at one batch), in Orca when it is there. Both are the person's: when `lightbox review` or `lightbox open` refuses `not_serving`, tell the person to run `lightbox install` rather than install it unasked.

## An expectation no picture shows

When your task records an expectation the person has not agreed to yet, such as "the export says how many meals it holds", run `lightbox add-text --title "<one line>" --body "<why, the flow and step>"` from inside the repo's worktree, with `--image <path> --version <n>` as `lightbox add` answered them when a screenshot shows it. It waits on the person's desk; their verdict comes back as feedback: `accept` (turn it into a baseline of your own, a test or a render) or `ignore` with their note. Close each with `lightbox done --text <text> --note "<what you did>"`.
