#!/usr/bin/env bash
# Starts lightbox, built from this tree, on 127.0.0.1 at the port given,
# against a copy of its own of the fixture store, until it is stopped:
# `trot-cli replay` and `trot-cli explore` run it. Each start has its own
# binary too (pictures/serve.py), so they run beside each other:
# trot-cli: several at once
set -euo pipefail
cd "$(dirname "$0")/.."
exec uv run --quiet pictures/serve.py "$1"
