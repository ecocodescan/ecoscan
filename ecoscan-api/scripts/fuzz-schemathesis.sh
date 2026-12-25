#!/usr/bin/env bash
# Contract tests are scoped to a disposable local Podman network.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
api="$(cd "$here/.." && pwd)"
root="$(cd "$api/.." && pwd)"
network="${ECOSCAN_NETWORK:-ecoscan_ecoscan-net}"
ca="${ECOSCAN_CA_CERT:-$root/.ecoscan-certs/ca/ecoscan-root-ca.crt}"
image=localhost/ecoscan-contract
podman build -q -t "$image" -f "$here/contract.Containerfile" "$here"
args=(--rm --network "$network" --read-only --tmpfs /tmp:rw,exec -e HOME=/tmp -e HYPOTHESIS_STORAGE_DIRECTORY=/tmp/hypothesis
      -v "$api/openapi/ecoscan-api.yaml:/contracts/openapi.yaml:ro"
      -v "$ca:/contracts/ca.crt:ro")
if [[ -f "$root/dashboard/pacts/EcoscanDashboard-EcoscanAPI.json" ]]; then
  podman run "${args[@]}" --entrypoint python \
    -v "$root/dashboard/pacts/EcoscanDashboard-EcoscanAPI.json:/contracts/pact.json:ro" \
    -v "$here/check-pact.py:/contracts/check-pact.py:ro" "$image" check-pact.py
fi
# Issue a single-use invitation to a unique test tenant. Only random hex enters SQL.
CONTRACT_CODE="$(openssl rand -hex 32)"
export CONTRACT_CODE
run="$(openssl rand -hex 10)"
digest="$(printf '%s' "$CONTRACT_CODE" | openssl dgst -sha256 -r | awk '{print $1}')"
[[ "$run" =~ ^[a-f0-9]{20}$ && "$digest" =~ ^[a-f0-9]{64}$ && -n "$CONTRACT_CODE" ]]
podman exec -i ecoscan-db sh -ec 'psql -X -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"' <<SQL
INSERT INTO registration_invites VALUES
  ('$digest','contract-$run','$run@example.org','org_admin',now()+interval '5 minutes');
SQL
podman run "${args[@]}" -e ECOSCAN_ORG -e CONTRACT_CODE -e CONTRACT_RUN="$run" \
  -e TRACE_CONTRACT -e SCHEMATHESIS_HOOKS=fixtures -e PYTHONPATH=/contracts \
  -v "$here/authenticated-contract.py:/contracts/fixtures.py:ro" \
  -v "$here/schemathesis.toml:/contracts/schemathesis.toml:ro" \
  "$image" --config-file /contracts/schemathesis.toml run openapi.yaml \
  --url https://ecoscan-api:8443 --tls-verify /contracts/ca.crt \
  --phases examples,fuzzing,stateful --max-examples "${EXAMPLES:-20}" --workers 1 --generation-database none \
  --checks not_a_server_error,status_code_conformance,content_type_conformance,response_schema_conformance \
  "$@"
