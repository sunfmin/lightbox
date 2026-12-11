#!/usr/bin/env bash
# The slow gate: what gate.sh lacks, run at promotion, never gate.sh itself
# (factorium.toml's [gate] slow). Each model of the design (truefit.toml's
# [[model]]) passes TLC within its limit, with its committed traces
# (`truefit --help`, "truefit model"): a model goes at promotion, as
# factorium-hand's wire-fits puts it ("The stages"), though `agent-cli help
# gate` (agent-cli 0.1.79) would run it in gate.sh. Its record,
# .truefit/models/*.json, is regenerated.
set -euo pipefail
cd "$(dirname "$0")"

truefit model >/dev/null
