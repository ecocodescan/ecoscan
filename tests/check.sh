#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
for file in install.sh */install.sh tests/*.sh deploy/cloud/*.sh dashboard/scripts/test-browser.sh ecoscan-api/scripts/*.sh; do
  bash -n "$file"
done
bash -n operations/verify-archive.sh
node --test operations/operations.test.mjs
for crate in ecoscan-cli ecoscan-api; do
  (
    cd "$crate"
    cargo fmt --all -- --check
    cargo clippy --locked --all-targets -- -D warnings
    cargo test --locked
  )
done
cmp ecoscan-api/openapi/ecoscan-api.yaml dashboard/openapi/ecoscan-api.draft.yaml
cd dashboard
node --test cloudflare/edge.test.mjs
npm ci --no-fund
npm run build
npm run test:operations
npm run test:budget
npm run test:unit
npm run test:pact
npm audit --audit-level=high
