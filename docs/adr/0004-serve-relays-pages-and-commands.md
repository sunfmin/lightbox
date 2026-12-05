# 0004. `serve` hands each connection to the pages or the commands

Status: accepted, 2026-12-05.

## Decision

`lightbox serve` listens on one loopback address (ADR 0001) and answers both a person's browser and the commands there. The runtime's server, `agent_cli_runtime::serve::Server`, answers the commands, unchanged, on a loopback port of its own; the browse pages are answered by a `tiny_http` server, the runtime's own HTTP library, on another.

The address `serve` listens on hands each connection whole to one of them by the first bytes of its first request, read without taking them: a `GET` or `HEAD` of any path but `/healthz` and `/readyz`, or a `POST` to `/api/submit`, goes to the pages (`lightbox_core::is_page`), anything else to the commands.

- Every page's view is a value of `lightbox_core::view`, read by `lightbox_service::browse`; the page draws it as HTML, and the same path under `/api` answers it as JSON, so a test reads what the page shows.
- The pages, their style and their script are built into the binary; the overlay of the pixels that differ is drawn in the browser, from the two blobs.
- The address is `--port` on 127.0.0.1, else `DEV_PORT_BASE` plus 95, refused with neither (`no_port`); `--listen` stays, as the gate's served tests give it, and the runtime still refuses one that is not loopback.
- A connection is handed whole, so one that mixes a page's `GET` and a command's `POST` reaches only the server of its first request. So a browser, which keeps its connections, speaks only to the pages: it submits a review to `/api/submit`, which the pages answer with `submit`'s `Request` and `Answer` through the same `handle`, and no command's path is under `/api`. A client only sends commands.

## Why

The runtime's server answers only a command's `POST` to its path, and serves no other route; its health checks, its log, and its drain on SIGTERM are what every tool keeps. Handing connections over keeps it whole rather than writing a second command server in lightbox, until the runtime serves a tool's own pages itself.
