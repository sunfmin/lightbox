# 0008. An upgrade restarts `serve` on its own

Status: accepted, 2026-12-06.

## Decision

`lightbox serve` watches the file at the path it was started by: every few seconds it compares that file's size, write time and inode with the ones it started with. Once the file was replaced or is gone, it sends itself SIGTERM, the runtime's server drains, and it exits; the LaunchAgent's KeepAlive (ADR 0002) starts it again, from the new file. The plist names the path the installer ran by, a Homebrew link, which an upgrade moves to the new version, so `brew upgrade` alone restarts it.

Until then, each command a client sends carries its release in a header, `Lightbox-Version`, and `serve` refuses one from a newer client, `server_outdated`, naming both releases; a client that names none is answered as before. `serve` answers its release at `/api/version`, and `lightbox doctor` names an installed agent's `serve` of another release than its own as a finding.

## Why

An upgrade replaced the binary and left the running `serve` on the old one for hours: every `add` routed to it was decided by the old rules, and its store was not migrated, until a person restarted the agent by hand. A step in the formula would be one more thing to keep in step, and a person may install the binary another way. Watching the file needs nothing from the installer, and the drain on SIGTERM is the runtime's own.

The runtime's server reads a request's headers only through its authenticator, so `serve` gives it one that lets every loopback caller in and reads the header as the caller's identity; the `Request` and the API stay as they were.
