# 0002. lightbox runs as a LaunchAgent

Status: accepted, 2026-12-05 (agreed with Felix in a design grilling). Moved whole out of ADR 0001, the design it is part of, to keep that within its budget.

## Decision

`lightbox install` installs the LaunchAgent `orca-studio.lightbox` (LimitLoadToSessionType=Background, bootstrapped into `user/<UID>`, like mac-host's orca-server.sh; mac-studio-setup's boot loader reloads every `orca-studio.*` Background agent after a reboot). `lightbox open` runs `orca tab create --url http://127.0.0.1:<port>` when Orca is there, else prints the URL.
