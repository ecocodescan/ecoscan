#!/usr/bin/env bash
# Creates separate test tenants on the local stack. Run after functional and browser checks.
set -euo pipefail
cd "$(dirname "$0")/.."
run() {
  SCANS="$1" WORKERS="$2" REPOS="$3" TEAMS="$4" FINDINGS="$5" READ_EVERY="$6" node --env-file=.env tests/stack.mjs --load --provision
}
run 500 8 100 10 10 5
run 50 4 10 3 1000 2
run 5 2 2 1 10000 1
if [[ "${FULL_FLEET:-0}" == 1 ]]; then
  run 100000 16 10000 1000 10 10
fi
