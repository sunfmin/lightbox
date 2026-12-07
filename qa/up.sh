#!/usr/bin/env bash
# Starts lightbox, built from this tree, on 127.0.0.1 at the port given,
# against a store of fixture batches of its own, until it is stopped:
# `trot-cli replay` and `trot-cli explore` run it.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --quiet -p lightbox --features local,serve,remote
exec uv run --quiet pictures/serve.py "$1"
