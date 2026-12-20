# Rust API architecture

The release unit includes the schema, API and UI contract. Keep ingestion credentials distinct from deployment credentials. Readiness checks current schema fields and representative runtime grants through migration 010 without reading tenant records. It does not replace a live scan and session exercise.

![Direct submissions and queued jobs share a scan transaction. Rollups refresh after commit.](../docs/images/delivery.svg)

[Local runbook](../LOCAL_SETUP.md) · [Deployment instructions](../DEPLOYMENT_INSTRUCTIONS.md)

## Responsibilities

| Area | Implementation |
|---|---|
| HTTP routing, extraction, JSON errors and OpenAPI | `src/api` |
| Tenant checks, authentication, batch admission and ports | `src/application` |
| Wire types, grading, limits and cursors | `src/domain` |
| SQLx repositories, password verification, TLS and metrics | `src/infrastructure` |
| Composition, shutdown and aggregation loop | `src/main.rs` |

For the native HTTPS listener, Rustls with AWS-LC restricts key exchange to X25519MLKEM768 and protocol to TLS 1.3. Clients verify the CA and service hostname. Keep both the configured database and optional read endpoint on trusted networks. Use `APP_ENV=production`, `HTTPS_ENABLED=true`, `TLS_AUTO_GENERATE=false`, `TLS_STRICT_PQC=true`, `COOKIE_SECURE=true`, `DB_SSL_MODE=verify-full`, and `AUTH_MODE=enforced`. Supply an independently generated JWT secret and scope issuer, audience, allowed origins and database roles to the deployment.

## Inside a scan request

| Stage | Code to read | Invariant |
|---|---|---|
| Route and admission | [Router](src/api/router.rs), [admission](src/api/admission.rs) | Limit the work admitted by this process and reject an invalid managed-origin credential before reaching ordinary handlers. |
| Request decoding | [Extractors](src/api/extractors.rs), [scan handlers](src/api/handlers/scans.rs) | Parse the authenticated caller separately from organization and repository fields in the body. |
| Application validation | [Scan service](src/application/scan_service.rs), [domain validation](src/domain/validation.rs) | Validate the tenant and request before spending a synchronous ingest permit. For a batch, check every organization. |
| Persistence | [PostgreSQL repository](src/infrastructure/postgres_repo.rs) | Compare the typed request digest, serialize repository changes and commit evidence and eligible state atomically. |
| Queued alternative | [Job implementation](src/infrastructure/jobs.rs) | A persisted owner is required. The worker checks current authorization again before writing the scan. |

For a concrete rollback case, imagine a batch with two scans. The first is new. The second reuses an existing ID with changed content. A conflict must leave the first absent and the previously committed receipt untouched. The [live HTTP suite](tests/live_http.rs) exercises this boundary. Two independent HTTP requests have no such shared transaction.

## Identity provisioning

An operator generates a random single-use code with at least 32 bytes of entropy in an approved secret manager. Through a privileged database client use a parameterized insert with the organization slug, email, SHA-256 digest of the code as lower-case hex, and the approved role. Deliver the original code privately. Never log it or put it in source control.

```sql
INSERT INTO registration_invites (org_slug, email_lower, token_hash, role, expires_at)
VALUES ($1, lower($2), $3, $4, now() + interval '1 hour');
```

Allowed invitation roles are `org_admin`, `team_lead`, `security_auditor`, `sustainability_manager`, `viewer` and `developer`. Code consumption and user creation share one transaction. Users submit `invitationCode` on registration. User role and organization come from trusted state. The API checks signed JWT claims against an active primary database session and ignores unsigned upstream identity headers. Password hashing uses bounded blocking work. Refresh credentials rotate, and logout revokes the session. Authentication returns the refresh value only in an HttpOnly cookie.

## Contract verification

The [offline Rust contracts](tests/contract.rs) check operation identifiers, path parameters, successful responses, ingestion limits, authentication alternatives and JSON error schemas. [Live Rust tests](tests/live_http.rs) compare the served JSON to the generated document and the served YAML to the checked-in export. They also check the database transaction boundary by sending an otherwise valid batch whose second item conflicts with a previously stored receipt. The first item must remain absent from history.

The [Schemathesis fixtures](scripts/authenticated-contract.py) create an invited administrator in a separate organization and seed a team, repository, scan and revocable session. Login, logout and rotation use isolated credentials or sessions. The example phase checks for a 2xx response from each control case. The fuzzing phase supplies tenant ownership, resource identifiers, valid Pub/Sub encoding and consistent carbon values for positive inputs. Negative inputs retain generated invalid values. The [live suite](../tests/stack.mjs) independently checks unauthorized and cross-organization requests, malformed envelopes, role binding, session revocation and replay.

The API validates the member fields shared between write requests and list responses before storing them. Clients must submit lower-case member emails and use the character sets in `TeamMember`. The dashboard normalizes email case. Existing member JSON is unchanged by this release.

## Data contract

Scans have a 16 MiB default body limit and up to 10,000 findings each. Batches support 1–100 entries. Retries use the same key and typed payload. The metadata contract is [OpenAPI 3.1](openapi/ecoscan-api.yaml). `methodologyVersion=ecoscan-1` identifies modeled fields. The [workspace measurement guide](../ARCHITECTURE.md) specifies units and the dashboard policy.

Use `limit` and `cursor` for directory and scan history reads. Keep the original filters, and follow `nextCursor` until it is absent. Team and repository cursors sort on score and numeric ID. History uses the scan timestamp and ID. Directory projections omit heavy fields. Fetch individual teams and repository lookups for their trends and findings. Live results may change during a paginated traversal.

HTTP 201 confirms a durable transaction. Summary freshness can lag that response. Inspect `rollup_jobs`, the queue age gauge and failure counter when the dashboard is stale. For safe rollout, migrate before starting new replicas and verify `/readyz`. Test restore and key rotation before tenant onboarding. No service-level guarantee follows from a local load run.

## CLI retry semantics

The client can retain a failed full scan locally for up to seven days. A replay preserves the body and idempotency key and authenticates again. The API remains responsible for tenant validation and receipt deduplication. A delayed delivery can arrive after a newer scan. Preserve observedAt on retries to avoid overwriting a newer result. Component receipts are history-only. Affected-file reports stay local.

## Observation order and comparison

The API serializes writes per organization and repository. A new repository uses `defaultBranch` if declared, otherwise the first reported branch. Team registration preconfigures main. Once registered the default is stable. Configure the authoritative branch before first publication, particularly for feature-first CI. The canonical time is `observedAt` with a five-minute future tolerance and a receipt-time fallback for legacy clients. Ties use insertion order. Receipt pagination uses the immutable UTC receipt timestamp and database ID. Restart old scan pagination after upgrade.

The latest eligible repository-wide observation on the default branch drives repository facts, the UTC daily snapshot and the review queue. Earlier uploads remain in history and compare to their own preceding observation. Stored comparisons are snapshots taken at receipt and are not rewritten on backfill. A first scan treats every finding as new. The diff counts duplicate occurrences by fingerprint. Review state groups identical occurrences and records detection, resolution, reopening and user edits. Fallback identities hash the rule, path, line and column. Old fallback IDs may appear as replacements after upgrade.

![A later arrival can describe an earlier observation. Component and feature scans also preserve the current repository score.](../docs/images/promotion.svg)

A comparison is scoped more narrowly than promotion. The [history index](../ecoscan-liquibase/db/changelog/changes/010-account-recovery-and-scope.sql) supports a lookup by tenant, repository, branch, scope, digest and descending observation order. The query also checks methodology. A first receipt with a new digest can become current while having no comparable predecessor.

## Authorization and operations

- Local access tokens use HS256 with a key identifier. For rotation deploy the next secret as the secondary verifier on every replica before switching the active secret. During cutover retain the former value in `JWT_PREVIOUS_SECRET` for the access-token lifetime plus skew, then remove it. Legacy tokens without an identifier are checked during the overlap.
- An optional external RS256 access token uses `OIDC_ISSUER`, a dedicated `OIDC_AUDIENCE`, and `OIDC_PUBLIC_KEY_FILE` pointing to one mounted public RSA JWK. Supply all three together. Tokens require scope `ecoscan:api`. An operator must link issuer and subject in `federated_subjects` to an active user. Local records determine organization and permissions. This is bearer verification with manual public-key rotation. Browser redirects, automatic JWKS discovery and provider logout are outside this adapter.
- Viewer and security auditor are read-only for scan and finding writes. Auditors can read audit events. Developers can submit scans and review findings. Leads and sustainability managers can approve exceptions. Sustainability managers and administrators can update policies, targets and the rule manifest. Administrators manage keys. CI credentials allow ingestion only. Specify expiry and both scope fields when possible. Names match case-insensitively. Rename scoped credentials with their resources by replacing the key.
- The optional repository policy replaces the organization policy for future scans. Threshold defaults are a minimum score of 80, maximum SCI of 1.5 and maximum debt ratio of 5 percent. Critical findings always fail the modeled gate. With no SCI input the gate remains pending. Targets compare current annual projections to the configured budgets. Check the unmodeled count before interpreting totals.
- Per-process admission uses socket IP, organization and principal limits, with a separate login cap. Forwarded client addresses are ignored. A proxy can share the socket allowance across clients. Use a trusted gateway for cross-replica quotas. Ingestion reserves permits before decoding based on the declared MiB. Missing length reserves the full pool. HTTP 429 and 503 include Retry-After. Request IDs are echoed in structured errors. Prometheus request labels use route templates. Keep metrics on a private network.

## Durable processing

A persisted user or database key can enqueue a single scan. Supply scanId to deduplicate by organization and submitting identity. A changed body conflicts. Workers select queued jobs with row locks and SKIP LOCKED, recheck permissions and use a savepoint for scan persistence. The receipt, job completion and removal of the raw job payload commit together. Crashes roll back the claim. Database failures retry after five seconds for up to three attempts. Terminal failures retain an error code. The job endpoint reports attempts and result. Monitor `ecoscan_scan_jobs_pending`, `ecoscan_scan_jobs_failed`, `ecoscan_http_duration_seconds` and the rollup series. Investigate failed jobs before submitting corrected data with a fresh ID.

Each replica also consumes a transactional rollup queue. A per-organization lock permits concurrent work across tenants and serializes refresh within one organization. Both loops finish their current transaction on shutdown. Enqueueing has no external broker dependency. Set storage alerts for backlog growth and apply quotas before the database fills.

### Which operation should you retry?

| Storage | Identity | What completion means |
|---|---|---|
| CLI outbox | Destination and original request ID | A server acknowledgement allows local removal. |
| `scan_jobs` | Organization, owner and scan ID | Terminal status carries a receipt or error code and drops the raw payload. |
| `scan_idempotency` | Organization and effective request key | A matching digest can return the earlier receipt. A different digest conflicts. |
| `rollup_jobs` | Pending change for the organization and team | Summary refresh and removal share a transaction. |

A worker taking a row lock then losing the database connection leaves the claim uncommitted. A handled transient failure instead increments attempts and advances `available_at`. A policy mismatch is terminal. Inspect the job's result before deciding whether a new submission is necessary.

## Dashboard read models

Directory results use deterministic ID tie-breakers. The leaderboard excludes pending teams. The separate challenge query combines eligible teams with organization-scoped coverage and daily metrics. Relative energy and emissions changes require a positive starting observation. SCI ranking requires modeled coverage. Avoid equating changes across changing team boundaries with causal savings.

The scan-job list applies owner or tenant administrator visibility and returns no job payloads. Finding detail binds the latest repository scan and matching fingerprint before returning remediation evidence. The review handler still uses the server revision as a precondition. Live aggregate reads can lag recent writes. See [the dashboard architecture](../dashboard/ARCHITECTURE.md).

## Render ingress

The explicit Render configuration accepts internal HTTP only with the production checks, Render marker, a single canonical HTTPS origin, redirect disabled and a 64-hex origin secret. The gateway removes any client-supplied origin credential by building an allowlist of forwarded headers. The API compares the expected secret in constant time and removes the header before downstream processing. It permits direct GET liveness for Render. Do not use this profile for a directly exposed container.

The deployment job checks the actual Git revision, authenticated readiness and rejection of a direct request before publishing Pages. Runtime database pools start at zero minimum and cap at five connections per instance in the pilot. The job workers poll idle queues every five seconds. This reduces query volume but can keep Neon awake while the API runs. Counters based on socket IP see the proxy, so apply edge rate limits wherever available. See [the selected deployment](deploy/render/render.yaml).

## Scope and account transactions

A repository lock serializes promotion. Observation time protects current facts even when the digest changes. Previous evidence must match branch, scope, ruleset and SCI methodology. Receipt history includes component, filtered and incomplete scans. The latest repository pointer, daily metrics and finding resolution change only on promotion. The server accepts a declared manifest only for promotion when the organization enforces its version and IDs. Clients omitting scope retain legacy repository behavior while enforcement is off.

The account handler requires a local administrator session and the caller's organization. It restricts role assignment to non-administrator human roles. Recovery codes are random, stored as digests, single-use and time-limited. Redemption updates the password through the bounded Argon2 worker pool, revokes sessions and commits an audit event atomically. External identity linking remains operator-managed.
