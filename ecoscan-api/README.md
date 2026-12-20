# EcoScan API

The Rust API accepts scanner metadata, manages sessions and serves repository history, reviews and sustainability reports. Axum and Tokio handle HTTP, SQLx connects to PostgreSQL, and Liquibase installs the schema before rollout.

![A synchronous upload waits for the transaction. A queued upload gets a job ID. Both paths can finish before summaries refresh.](../docs/images/delivery.svg)

[Architecture](ARCHITECTURE.md) · [OpenAPI](openapi/ecoscan-api.yaml) · [Local runbook](../LOCAL_SETUP.md) · [Deployment](../DEPLOYMENT_INSTRUCTIONS.md)

## Local use

Run `./install.sh up` from this directory with Bash, Podman, Compose and OpenSSL. **Startup and shutdown wipe this isolated database.** Keep the sibling `ecoscan-liquibase` checkout or set `ECOSCAN_LIQUIBASE_IMAGE` to a prebuilt image carrying the matching changelog. The script generates local credentials and certificates. It does not import dashboard examples.

| Resource | Address |
|---|---|
| Readiness | [GET /readyz](https://localhost:8444/readyz) |
| API description | [OpenAPI JSON](https://localhost:8444/api/v1/openapi.json) and [YAML](https://localhost:8444/api/v1/openapi.yaml) |
| Prometheus | [GET /metrics](https://localhost:8444/metrics) |
| Local registration | `POST /api/v1/auth/register` |
| Ingestion | `POST /api/v1/scans` and `POST /api/v1/scans/batch` |

Local identity bootstrap is limited to the default organization. The first user becomes `org_admin` and subsequent users default to `developer`. The submitted role label cannot grant privileges. The managed flow requires a one-use invitation. See [provisioning](ARCHITECTURE.md).

Send a Bearer access JWT for user operations. Send `X-EcoScan-Api-Key` on ingestion only. The local convenience value comes from `ECOSCAN_INGEST_API_KEY`. Supplying it disables production startup. Use management endpoints to issue scoped keys in production. Only explicit HTTPS origins in `CORS_ALLOWED_ORIGINS` can use credentialed browser requests.

## Follow a submission

Use the [integrated smoke test](../LOCAL_SETUP.md#read-the-smoke-test-like-a-trace) for an example that also has a dashboard. For a client integration, use the following sequence. Paths in this example include the API prefix.

1. Read `GET /healthz` for process liveness, then `GET /readyz` for database readiness. A healthy process can still have a schema or permission problem.
2. Generate the body with [CLI preview](../ecoscan-cli/README.md#first-scan-from-source). Inspect `organization`, `repository`, `gitBranch`, `scanScope` and model inputs. Use a scoped ingestion credential for the write and a user session for reads.
3. Send `POST /api/v1/scans` with JSON and a stable `Idempotency-Key`. Save the returned `scanUuid`. For `POST /api/v1/scan-jobs` save `jobId` instead and check the job's `result` after completion. Queuing requires a persisted identity. The local environment key has no database owner.
4. Read `GET /api/v1/scans/{scanUuid}`, then its `/findings`, `/comparison` and `/sci` subresources. A receipt marked `promoted: false` is still valid evidence. Check the [promotion timeline](../ARCHITECTURE.md#which-scan-changes-the-score) before debugging rollups.

| Response | Next step |
|---|---|
| 201 Created | Save the committed receipt. Allow aggregate reads to catch up. |
| 202 Accepted | Read the job as its submitting user or an administrator. Check attempts and the terminal result. |
| 401 or 403 | Verify the session or publisher, organization and scope. A machine key cannot perform dashboard reads. |
| 409 Conflict | Check for a changed body under the same ID, a stale review revision or a required pack mismatch. Resolve the specific conflict first. |
| 422 Unprocessable Entity | Inspect the validation error and compare the field with OpenAPI. A corrected submission needs its own identity if the earlier one was stored. |
| 429 or 503 | Respect `Retry-After` when present. For an identical retry retain the original ID and payload. |

## Build and test

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
./scripts/export-oas.sh
```

The default command runs unit tests and the [offline provider contract suite](tests/contract.rs). It lists the live tests as ignored because they write to a real database. With the disposable integrated stack running, execute them from this directory.

```sh
cargo test --locked --test live_http -- --ignored --test-threads=2
```

The [Tokio and reqwest suite](tests/live_http.rs) uses the parent directory's `.env` and public test CA. Set `ECOSCAN_TEST_ROOT` to an absolute path for another disposable installation. The target host is fixed to loopback. The client accepts only TLS 1.3 with X25519MLKEM768 and verifies the certificate. It creates independent local accounts through registration. No administrator key is required for the Rust tests.

Export after changing a handler or schema. The script updates the sibling dashboard copy when present. The drift test checks the provider export. The complete disposable profile in [the workspace](../README.md) supports `./scripts/fuzz-schemathesis.sh`. Generate the browser contracts first with `npm run test:pact` in the dashboard directory. When the Pact file is present, the runner checks request parameters, authorization headers, JSON bodies and response examples against OpenAPI.

**Run only on a disposable Podman stack.** The runner uses `podman exec` on `ecoscan-db` to issue a short-lived invitation. It creates accounts, sessions, teams, scans and API keys. The installer resets these records during the next local reset. Each operation gets a successful example, followed by generated positive and negative cases. Warnings fail the run. For a larger run or a replay use the following commands.

```sh
EXAMPLES=40 ./scripts/fuzz-schemathesis.sh
EXAMPLES=30 ./scripts/fuzz-schemathesis.sh --seed 32574034811223413825161697192356523974
```

The seed controls Schemathesis generation. Temporary credentials, UUIDs and tenant names change between runs.

Build `Dockerfile.e2e` for the [portable deployment](../deploy/kubernetes/README.md). Use the [Render Blueprint](deploy/render/render.yaml) with the standalone Dockerfile for the managed pilot. The Fly, Cloud Run and older GKE examples remain historical.

## Native client verification

Use `ecoscan scan . --metadata-preview` to inspect the camelCase scan contract without creating a row. Send a nonempty full scan with `--api-strict` to require acknowledgement. The client retries the same UUID and body on transient failures. The [delivery test](../ecoscan-cli/tests/delivery.rs) verifies authentication headers, TLS, replay and rejection with a temporary server.

## Fleet API

The [generated specification](openapi/ecoscan-api.yaml) covers 60 operations. Paths below are relative to `/api/v1`. Apply Liquibase through 010 before upgrading the API. Existing local certificates can be renewed with `./install.sh prepare` from the workspace root. Restart the affected test containers after renewal.

| Workflow | Endpoints and behavior |
|---|---|
| Submit scans | `POST /scans` returns a committed receipt. `POST /scans/batch` commits all entries together. `POST /scan-jobs` persists one job and returns 202. Poll `GET /scan-jobs/{jobId}` as the submitting user or an organization administrator. |
| Review a scan | `GET /scans/{scanUuid}/findings`, `/scans/{scanUuid}/comparison` and `/scans/{scanUuid}/sci` return the full finding pages, branch delta and model inputs respectively. |
| Check coverage | `GET /repositories/coverage`, `/repositories/health`, `/repositories/unscanned` and `/repositories/stale?days=7` use the default branch. `GET /repositories/branches?repo=org%2Fservice` lists branch heads. |
| Triage findings | `GET /findings?repo=org%2Fservice`, `GET /findings/summary`, `GET /findings/{findingId}` and `GET /findings/{findingId}/history`. Use PATCH with the current revision to comment, assign or request an exception. |
| Manage settings | GET and PUT `/policies`, `/targets` and `/rules`. The rules resource stores a version, sorted IDs and optional enforcement. With enforcement, inconsistent publications return 409 or fail in the queued worker. GET `/targets/progress` shows remaining annual budgets. |
| Record measurements | POST `/measurements` with a unique sourceId. GET lists persisted samples. POST `/carbon/estimate` calculates one scenario and POST `/carbon/compare` compares two with a shared boundary. GET `/carbon/regions` currently returns the bundled GCP catalog and accepts If-None-Match. |
| Protect CI | Specify optional `team` and `repository` when creating a key. POST `/auth/api-keys/{keyId}/rotate` immediately replaces its secret. DELETE `/auth/api-keys/{keyId}` revokes it. A machine key cannot read job results. |

Use `limit` (1–200) and `after` with the last returned `nextAfter` for the new collection endpoints. A null continuation ends the list. The original scan and directory endpoints continue to use opaque `cursor` tokens.

Example review payload for `PATCH /api/v1/findings/42`

```json
{"revision":3,"status":"in_progress","assignee":"Platform","comment":"Checking the cache policy"}
```

Refresh the record on 409. The reviewer can clear an assignment with an empty string. Exceptions require a reason and a future RFC 3339 `expiresAt` within 365 days. After expiry the finding reads as open. A subsequent promoted clean default-branch scan covering the rule can resolve it. Review status does not alter the scanner's evidence or remove findings from the gate.

Example measured sample for an existing repository

```json
{
  "sourceId":"8f3bb9dd-5194-443b-a19a-c19914ccf235",
  "repository":"org/service", "measuredAt":"2026-12-01T00:00:00Z",
  "windowStart":"2026-11-30T23:00:00Z", "energySource":"meter A", "energyErrorKwh":0.1,
  "energyKwh":2, "gridGPerKwh":100, "embodiedG":20,
  "requests":2000, "boundary":"application compute", "intensitySource":"site meter and grid report"
}
```

The result is 110 g CO₂e per 1,000 requests. The [measurement walkthrough](../dashboard/docs/sustainability-methodology.md) uses this as the baseline for a second window. An identical sample with the same organization and `sourceId` can be retried. Changing that sample under the same ID returns 409. Measurements are reported by the client and remain separate from projected annual totals. Use [the architecture guide](ARCHITECTURE.md) for permissions, worker recovery and measurement limitations.

## Dashboard queries

- Use `GET /api/v1/leaderboard/challenge?category=improvement&days=90` for up to 25 eligible teams. Categories are score, improvement, sci, carbon, energy, coverage and remediation. Coverage has a fixed seven-day freshness threshold. Daily changes require two observations.
- Use `GET /api/v1/scan-jobs` for the latest 25 jobs visible to the caller. Organization administrators can see all jobs for that organization. The by-ID endpoint retains its ownership check.
- Use `sort=score|name|waste|issues` on team, repository and leaderboard lists. Use limit and offset for alternate orders. Existing score cursors remain available on team and repository reads.
- Filter findings by repo, severity, status, assignee and search. The active filter includes open and in-progress findings and expired exceptions. The detail response can include latest-scan evidence.
- The [consumer guide](../dashboard/API_INTEGRATION.md) explains the generated operation map and browser projections. Consult the [dated verification record](../tests/RESULTS.md) for previously exercised interactions.

## Account and receipt changes

Apply migration 010 and [runtime grants](../ecoscan-liquibase/scripts/runtime-grants.sql) first. A signed-in administrator uses `POST /api/v1/auth/accounts` with email, action and optional role. Actions are `invite`, `revoke`, `recover` and `role`. Invites last 24 hours. Recovery lasts 15 minutes. Redeem recovery through `POST /api/v1/auth/recover` with email, code and new password. Use the separate operator process for administrators. Session revocation covers role and password changes.

Inspect `scanScope`, `promoted`, `rulesetVersion`, `rulePackVersion`, `expectedPackVersion` and `methodologyVersion` on receipts. Ingestion accepts historical clients. Restrict older publishers to full scans. Measurements accept `windowStart`, `energySource` and `energyErrorKwh` alongside the existing sample fields.
