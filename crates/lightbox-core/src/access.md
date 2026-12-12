How to open the desk on a phone or another computer and diagnose HTTP 403 and 415.

## Forward the port

`lightbox serve` listens only on loopback. Keep the tunnel private because the same port accepts commands that write to the store.

1. On the host running lightbox, get the port from the `url` that `lightbox open` returns for the installed server. If you started `lightbox serve` yourself, use the port in its `serving` URL.
2. On the device with the browser, forward a local port to `127.0.0.1` at that port on the host. For example, if the server listens on port 7878, run `ssh -N -L 127.0.0.1:7878:127.0.0.1:7878 user@host` with your SSH login and host. On a phone, use the same local forwarding settings in an SSH client.
3. Keep the tunnel open and visit `http://127.0.0.1:7878/` on that device. Use the local port if you chose a different one.

## Put pictures on the desk

From a git worktree with an `origin`, send existing screenshots to the server in one batch per worktree. Use the server's port on the host or the forwarded port on the client. For example, to add a directory of sample images without retiring any missing pictures, run `lightbox --server http://127.0.0.1:7878 add --partial screenshots/` (see `lightbox add --help`).

Open `/?batch=<id>&all=1` with the returned `batch` to see even unchanged pictures and batches that have yet to land. Refresh the desk to see landed pictures by project.

## When a request is refused

- **403** — Both pages and commands require a `Host` of `127.0.0.1`, `[::1]` or `localhost`, optionally with a port. If present, `Origin` must be `http://` or `https://` followed by one of those hosts and an optional port. The server refuses `Sec-Fetch-Site: cross-site`. Open the loopback URL directly in the browser. A proxy's public hostname fails these checks even if the proxy connects over loopback.
- **415** — For a desk POST such as `/api/submit` or `/api/look`, send exactly one `Content-Type: application/json` header with the JSON body. A missing, repeated or wrong content type gives 415. Send that header for JSON commands too (`lightbox help api`). A command with a missing or unsupported content type returns 400.
