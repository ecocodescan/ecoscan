#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
suite="${1:-mock}"
profile=standard
matrix=0
mounts=()
image=localhost/ecoscan-browser
if [[ "$suite" == enterprise ]]; then profile=enterprise; fi
if [[ "$suite" == browsers ]]; then matrix=1; fi
podman build -q -f containers/e2e/playwright.Containerfile -t "$image" .
if [[ "${1:-mock}" == ct ]]; then
  podman run --rm --shm-size=512m "$image" npm run test:ct
  exit
fi
network="${ECOSCAN_NETWORK:-ecoscan_ecoscan-net}"
host=ecoscan-frontend
cert="${ECOSCAN_WEB_CERT:-$PWD/../.ecoscan-certs/web/server.crt}"
specs=(integrated.spec.ts https-pqc.spec.ts)
mode=1
if [[ "$suite" != api ]]; then
  network=ecoscan-mock-$$
  host=ecoscan-mock-$$
  cert="$(mktemp)"
  trap 'podman rm -f "$host" >/dev/null 2>&1 || true; podman network rm "$network" >/dev/null; rm -f "$cert"' EXIT
  podman build --format docker -q -f Dockerfile -t localhost/ecoscan-mock .
  podman network create "$network"
  podman run -d -e VITE_MOCK_PROFILE="$profile" --name "$host" --network "$network" localhost/ecoscan-mock
  for i in {1..40}; do
    if podman healthcheck run "$host" >/dev/null 2>&1; then break; fi
    if [ "$(podman inspect -f '{{.State.Running}}' "$host")" != true ]; then podman logs "$host"; exit 1; fi
    sleep 1
  done
  podman cp "$host:/etc/nginx/certs/server.crt" "$cert"
  specs=(dashboard.spec.ts workspace.spec.ts accessibility.spec.ts https-pqc.spec.ts)
  if [[ "$suite" == enterprise ]]; then specs=(enterprise.spec.ts); fi
  if [[ "$suite" == visual ]]; then
    specs=(visual.spec.ts)
    mkdir -p playwright/e2e/visual.spec.ts-snapshots playwright/test-results
    mounts=(-v "$PWD/playwright/e2e/visual.spec.ts-snapshots:/app/playwright/e2e/visual.spec.ts-snapshots" -v "$PWD/playwright/test-results:/app/playwright/test-results")
  fi
  if [[ "$suite" == browsers ]]; then
    image=localhost/ecoscan-browser-matrix
    podman build -q -f containers/e2e/matrix.Containerfile -t "$image" .
    specs=(workspace.spec.ts)
  fi
  mode=0
fi
podman run --rm --network "$network" --shm-size=512m \
  "${mounts[@]}" -v "$cert:/tmp/web.crt:ro" -e PLAYWRIGHT_SPKI_CERT_PATH=/tmp/web.crt \
  -e PLAYWRIGHT_BASE_URL="https://$host:8443" -e PLAYWRIGHT_API="$mode" -e ECOSCAN_MATRIX="$matrix" -e ECOSCAN_ORG \
  "$image" node node_modules/@playwright/test/cli.js test -c playwright/playwright.config.ts --workers=2 --retries=0 "${specs[@]}"
