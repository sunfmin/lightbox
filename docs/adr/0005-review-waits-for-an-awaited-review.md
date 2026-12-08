# 0005. `review` waits on a review opened before the person submits it

Status: accepted, 2026-12-05; amended 2026-12-08 by ADR 0028 (the review is given on the desk, at its batch alone).

## Decision

`lightbox review` (ADR 0001's blocking path) is two commands of `handle`, both sent to the path `/review`, and a loop in the binary between them:

- `Request::Review` adds the batch as `add` does and, in the same transaction, opens its review: a `reviews` row with no `submitted_at`, and marks the batch `awaited`. Its id is known before the person submits, so a timeout can name the review that `lightbox feedback <review>` reads later.
- `Request::Awaited` answers that review `Waiting` until it is submitted, then its unread comments, marked read, as `feedback` answers them. The binary asks every half second until then or its `--timeout`, past which it exits with `timed_out`'s own code.
- `submit` of a batch whose opened review is still unsubmitted fills that row instead of adding one. Delivery routes every review of an `awaited` batch to the waiting agent, never to an issue. The desk lists it as awaited until it is submitted.
- Before it waits, the binary writes one JSON line on stderr naming the review, its batch and the desk's address at it, which it shows in Orca as `open` does: the server's desk with `--server`, else `serve`'s on this machine.

## Why

The server keeps no state between calls, and a call held open for half an hour would outlive the HTTP client's patience; polling the store is the one path that works the same in-process and served. The `reviews` table is rebuilt by a migration step of its own so that `submitted_at` may be null, which the schema allows only for a pending review of a batch.
