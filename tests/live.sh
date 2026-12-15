#!/usr/bin/env bash
# Run against an existing, disposable Podman installation. This script never resets it.
set -euo pipefail
cd "$(dirname "$0")/.."
stack="$(cd "${ECOSCAN_TEST_ROOT:-$PWD}" && pwd)"
export ECOSCAN_TEST_ROOT="$stack"
export ECOSCAN_CA_CERT="${ECOSCAN_CA_CERT:-$stack/.ecoscan-certs/ca/ecoscan-root-ca.crt}"
export ECOSCAN_WEB_CERT="${ECOSCAN_WEB_CERT:-$stack/.ecoscan-certs/web/server.crt}"
org="$(node --env-file="$stack/.env" -p 'process.env.ECOSCAN_ORG || "acme"')"
export ECOSCAN_ORG="$org"

podman exec -i ecoscan-db sh -ec 'psql -X -U "$POSTGRES_USER" -d "$POSTGRES_DB"' < ecoscan-liquibase/scripts/verify.sql
cargo test --locked --manifest-path ecoscan-api/Cargo.toml --test live_http -- --ignored --test-threads=2
node --env-file="$stack/.env" tests/stack.mjs --provision
if [[ "$stack" == "$PWD" ]]; then node --env-file="$stack/.env" tests/federation.mjs; fi
bash ecoscan-api/scripts/fuzz-schemathesis.sh
for mode in api mock ct; do
  bash dashboard/scripts/test-browser.sh "$mode"
done
