#!/usr/bin/env bash
# The slow gate: what gate.sh lacks, run at promotion, never gate.sh itself
# (factorium.toml's [gate] slow). Each model of the design (truefit.toml's
# [[model]]) passes TLC within its limit, with its committed traces
# (`truefit --help`, "truefit model"): a model goes at promotion, where
# there is a `[gate] slow` (`agent-cli help gate`). Its record,
# .truefit/models/*.json, is regenerated.
set -euo pipefail
cd "$(dirname "$0")"

truefit model >/dev/null
