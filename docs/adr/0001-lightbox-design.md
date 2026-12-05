# 0001. lightbox's design

Status: accepted, 2026-12-05 (agreed with Felix in a design grilling).

## Decision

lightbox shows a person the screenshots AI agents generate, lets them annotate and judge them in their own browser, and hands the feedback back to the agents. It works on image files only: it never takes screenshots itself (render tests of any platform do: web, Apple via agent-xcode, others).

- Store: one SQLite db at the agent-cli default `$XDG_DATA_HOME/lightbox/lightbox.db` (`~/.local/share`), images content-addressed by sha256 in `~/.local/share/lightbox/blobs/` (same content stored once). Every version is kept; `doctor` reports the space used. No gc yet.
- Identity of an image: project = the git origin URL normalized (e.g. `github.com/sunfmin/todo`), so every worktree of a repo (factorium workers' included) shares one history; plus the path relative to the repo root.
- Ingest: explicit. `lightbox add <file|dir…>` is called by a render test or agent after it renders. One call = one batch, recording worktree, branch, commit, time and who submitted it.
- Versions: a new version only when the content hash differs from the image's latest version; otherwise the batch just records that it saw it.
- Baseline: the latest version the person marked "pass"; with none, the previous version; the first version has none.
- UI: an always-on `lightbox serve` on `127.0.0.1:$DEV_PORT_BASE+95` only (no tailnet/public listen, no login). Grouped project → batch → directory; by default only images new or changed in the batch; each image has a history view; one page for every project on the machine. Baseline vs new side by side and overlaid with the difference highlighted.
- Annotations (v1): a comment on a point or a rectangle, in image pixel coordinates; a verdict per image (pass / needs change); one summary per review. Not in v1: threads, resolve/reopen, multiple people, @mentions.
- Two ways feedback reaches agents, and only these:
  - Blocking: `lightbox review <file|dir…>` adds, opens the review page for that batch, waits until the person submits (with a timeout and its own exit code), prints the feedback JSON.
  - Non-blocking: each review the person submits on the browse page becomes ONE factorium issue on the checkout whose origin matches the project (`factorium checkout list`), its body only pointing at `lightbox feedback <review-id>`; the feedback lives in the db, not copied into the issue. No matching checkout: the review is marked undelivered, visible in the UI.
- Feedback states: unread → read (`lightbox feedback` prints unread and marks them read) → done (`lightbox done <id> [note]`); the UI shows each comment's state and the agent's note on the next round.
- Running: `lightbox install` installs the LaunchAgent `orca-studio.lightbox` (LimitLoadToSessionType=Background, bootstrapped into `user/<UID>`, like mac-host's orca-server.sh; mac-studio-setup's boot loader reloads every `orca-studio.*` Background agent after a reboot). `lightbox open` runs `orca tab create --url http://127.0.0.1:<port>` when Orca is there, else prints the URL.

Prior art for the review UI: Argos (github.com/argos-ci/argos, MIT) — point/region comments, approve/reject, baseline comparison.
