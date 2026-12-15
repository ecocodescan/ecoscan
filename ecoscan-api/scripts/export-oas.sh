#!/usr/bin/env bash
set -euo pipefail

# Exports OpenAPI 3.1.0 YAML directly from Rust utoipa schemas into openapi/ecoscan-api.yaml
# and syncs dashboard/openapi/ecoscan-api.draft.yaml.
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
API_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
ROOT_DIR="$(cd "${API_DIR}/.." && pwd)"

cargo run --offline --manifest-path "${API_DIR}/Cargo.toml" -- --export-oas "${API_DIR}/openapi/ecoscan-api.yaml"

if [ -d "${ROOT_DIR}/dashboard/openapi" ]; then
  cp "${API_DIR}/openapi/ecoscan-api.yaml" "${ROOT_DIR}/dashboard/openapi/ecoscan-api.draft.yaml"
  echo "Synced ${ROOT_DIR}/dashboard/openapi/ecoscan-api.draft.yaml (OpenAPI 3.1.0)"
fi
