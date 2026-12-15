#!/usr/bin/env bash
set -euo pipefail

# Starts isolated blank TLS PostgreSQL 17 + Liquibase + ecoscan-api in containers.
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
API_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
exec "${API_DIR}/install.sh" up
