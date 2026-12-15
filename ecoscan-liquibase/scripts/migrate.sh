#!/usr/bin/env bash
set -euo pipefail

# Delegates to ../install.sh to apply Liquibase schema migrations over TLS.
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
export ECOSCAN_LIQUIBASE_COMMAND="${1:-update}"
exec "${ROOT_DIR}/install.sh" up
