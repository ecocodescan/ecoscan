#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
image=${1:-localhost/ecoscan-dashboard:e2e}
out=${2:-"$PWD/reports"}
mkdir -p "$out"
npm sbom --sbom-format cyclonedx --package-lock-only >"$out/dashboard.cdx.json"
npm audit --audit-level=high
podman image exists "$image"
# Stream a local image archive so the scanner never needs a privileged container socket.
podman save --format docker-archive "$image" | podman run --rm -i \
  "${TRIVY_IMAGE:-docker.io/aquasec/trivy:latest}" image --input - \
  --scanners vuln --severity HIGH,CRITICAL --exit-code 1 --format json >"$out/image-scan.json"
