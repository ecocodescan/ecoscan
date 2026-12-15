# EcoScan architecture

Keep the API, its two OpenAPI copies, the UI and the migration chain in one reviewed revision. The release diagram describes the order for persistent deployments. The Podman reset flow is local only.

![Proposed release sequence](docs/images/release.svg)

[Deployment instructions](DEPLOYMENT_INSTRUCTIONS.md)

[Local setup and end-to-end runbook](LOCAL_SETUP.md) · [Shared GitHub checks](.github/workflows/ci.yml)

## Managed pilot

![Hosted request path](docs/images/cloud.svg)

The public origin serves static Vue assets directly. An advanced-mode Pages Function forwards API requests to a single configured Render HTTPS origin. It strips untrusted proxy headers and adds its own origin credential. The API verifies this credential before processing ordinary application requests. User and scanner authorization still happens in Rust. The only direct unauthenticated GET handler at the Render origin is liveness. Readiness queries the database through SQLx. The edge never forwards metrics. The browser and scanner both use the public hostname.

The managed pilot explicitly accepts TLS termination at Render with HTTP inside its ingress. Native production and Podman keep the strict HTTPS listener. SQLx uses a separate TLS provider and verifies the PostgreSQL hostname in both deployment profiles. The Podman PostgreSQL server enforces the local hybrid group. The hosted database path makes no such guarantee.

GitHub Actions uses a direct Neon connection as the migration owner. The runtime role has explicit application grants and the API has no DDL startup path. A release deploys a reviewed main revision, checks that Render reports it live, checks database readiness and then uploads the matching dashboard. Schema changes must be compatible with both the running and incoming services. Free compute can sleep, so pending work survives in the database until an instance wakes. See [deployment limits and recovery](DEPLOYMENT_INSTRUCTIONS.md).

## Podman and Kubernetes data flow

```mermaid
flowchart LR
  User[Browser] -->|TLS| Web[nginx and Vue]
  Web -->|verified TLS| API[Stateless Rust API]
  CI[Native CLI] -->|JSON over TLS| API
  API -->|short transaction| PG[(PostgreSQL)]
  Jobs[Durable scan worker] -->|claim job and commit receipt| PG
  Worker[Rollup worker] -->|read outbox and update summaries| PG
  LB[Liquibase job] -->|schema before rollout| PG
```

The local Compose profile exposes nginx and the API separately on loopback. The Kubernetes base routes both web requests and CLI submissions through the HTTPS frontend. Use layer 4 ingress when the original handshake must reach nginx. Each application hop requires TLS 1.3 and X25519MLKEM768 in the supplied Podman stack. The local CA signs ordinary ECDSA certificates. The hybrid exchange protects key establishment. Certificate signatures remain classical. HTTP listeners only redirect. The optional CLI history viewer is a loopback-only HTTP tool. Use the HTTPS dashboard for shared access.

The API authenticates local JWTs against active sessions in PostgreSQL. Optional external RS256 tokens require pre-linked identities and a dedicated audience. It uses the stored subject, role and organization, rejects tenant mismatches and limits ingestion keys to write endpoints. Production requires an invitation, a native certificate or the explicit Render ingress profile, Secure cookies, verified database connections and an explicit JWT secret. The browser holds the access token in memory. Its rotating refresh credential is an HttpOnly cookie scoped to the authentication routes. Same-origin routing avoids cross-site cookie requirements.

## Verification boundaries

The [rule book](ecoscan-cli/RULEBOOK.md) contains 334 entries across 307 rule IDs. The CLI sends metadata and measurement assumptions. The API validates them against its domain model, and the exported OpenAPI schema is shared with the UI. Consumer Pact examples check the client contract. Schemathesis exercises the running provider using temporary identities and seeded data. A host-side Rust HTTP client verifies the running service over loopback with the test CA, checks its deployed schema and exercises transaction rollback. Node tests cover provisioning, tenant separation and load. Chromium tests submit a real scan and read the stored finding through the dashboard. See the [verification record](tests/RESULTS.md) for run sizes and remaining release checks.

## Local analysis scope

Vue and Podman sources are scanned on the developer or CI host. Changed, staged and affected-file scans stay local. Full traversal of a component or filtered selection can create a history-only receipt. Measurements require a separate explicit write. The CLI fingerprints the Git-relative root, registry, filters, exclusions, redaction, policy and optional pack version. SHA-256 identifies comparable inputs and provides no proof that a client executed the declared detectors. Preview suppresses both API and OTLP transmission. The optional [CLI retry queue](ecoscan-cli/ARCHITECTURE.md) holds undelivered payloads. The PostgreSQL rollup queue tracks work after ingestion. They have independent retention and recovery paths.

## Ingestion and consistency

1. The CLI limits repository publication to nonempty full scans. It reads the working tree locally, assigns a UUID and serializes a bounded envelope. The optional metadata export carries the same scan ID as the upload. Paths, file names, locations, rules, remediation hints and Git identity can still be sensitive. Inspect exports before enabling publication for a new project.
2. The API validates the organization and bounds. Admission uses at most half the primary pool. The transaction serializes a tenant and idempotency key, hashes the typed request and returns a previous receipt for an identical retry. Changed content under the same key yields HTTP 409. The single-scan header takes precedence over `scanId`. Include unique `scanId` values for safe batch retries.
3. Each scan stores its receipt, bulk findings, current repository facts, audit entry and pending aggregation work atomically. A batch succeeds or rolls back together. Repository identity is organization plus case-insensitive repository name. Comparisons use the preceding observation for the same branch, scope, rule digest and methodology. The API checks the repository watermark separately. Only an eligible repository-wide default-branch scan can update the dashboard and resolve findings. An enforced pack limits resolution to its selected IDs. A pack used without enforcement is history-only. Older and feature scans remain in receipt history. See [observation order](ecoscan-api/ARCHITECTURE.md).
4. Each API replica can run the worker. A PostgreSQL transaction advisory lock elects one active rollup worker per organization. It reads up to 10,000 queued changes, deduplicates team and organization IDs and removes jobs only after refreshing the summaries. An aborted transaction retains the jobs. Rollups are eventually consistent. Monitor `ecoscan_oldest_rollup_seconds` and `ecoscan_rollup_failures_total`. Inspect stuck jobs before retrying a failed rollout.
5. Daily history uses the last observed values per UTC date. The UI displays observations in trailing 7, 90 and 365 day windows. There is no interpolation across gaps. Promoted repository snapshots use observation time with a receipt fallback and higher-level snapshots use refresh time. Multiple daily scans replace the snapshot and remain separately available in scan history.

## Measurement contract

The reference is the [Green Software Foundation SCI specification](https://sci.greensoftware.foundation/). The `ecoscan-1` boundary models a year of application compute, allocated hardware and network traffic. Values are scenarios generated from workload assumptions. A static scan cannot measure the production power draw or prove an emissions reduction.

| Variable | Unit and meaning |
|---|---|
| E | Annual operational kWh, including facility overhead and operational network energy |
| I | Location grid intensity in grams CO₂e per kWh |
| O | Operational emissions in grams CO₂e, E × I |
| M | Allocated annual embodied grams CO₂e, including modeled network embodied emissions |
| R | Annual requests divided by 1,000, including fractional thousands |
| SCI | (O + M) / R, reported in grams CO₂e per 1,000 requests |

For example, 20 kWh at 200 g/kWh plus 1 kg embodied over 5 million requests yields 1 g CO₂e per 1,000 requests. Hardware allocation uses embodied mass × reporting time / lifetime × resource share. The CLI reports operational electricity separately from a modeled total that also contains a network embodied-energy equivalent. Only the operational quantity enters O. The API verifies this product and recalculates the model's total and SCI. It weights fleet SCI by request volume using the latest modeled repository per workload. Legacy scalar-only scans lack that denominator and are excluded from the weighted rate. A zero aggregate without modeled coverage is unavailable, not evidence of carbon-free operation. Compare only matching boundaries, units, methodology and equivalent workloads. Avoid double-counting shared services or requests.

Eco-Score and the quality gate are EcoScan policy. The CLI supplies the score or the API calculates a fallback. Grade thresholds are A+ at 95, A at 85, B at 75, C at 60, D at 40 and F below 40. Unscanned repositories have grade N/A. The dashboard gate checks score ≥ 80, SCI ≤ 1.5, zero critical issues and remediation debt ≤ 5%. Missing SCI leaves the gate pending. Configurable CLI gates can be stricter. Avoidable energy and electricity costs are estimates. The sample UI's savings equivalents and historical changes are illustrative.

## Capacity and operations

Ten thousand repositories sending one to ten scans per day generate about 0.12 to 1.16 scans per second on average. Synchronized CI bursts drive the peak. At 100,000 scans/day and 100 findings per scan there are 10 million finding rows/day. Plan retention from measured bytes per scan, indexes, WAL, replicas and backups. The [mixed workload](tests/RESULTS.md) uses ten findings per scan for the fleet and tests heavier payloads separately.

Keep a connection budget per database. With three replicas and a rolling surge of one, a 20-connection pool may need 80 connections plus migration, maintenance and operator headroom. A separate read replica adds its own pool and replication lag. Serve identity reads from the primary. Scale stateless API replicas and remeasure before introducing a queue service. Workers partition work by organization. Measure the full organization refresh and lock waits for a single very large tenant. The durable job queue supports bursts and transactional recovery.

The [dashboard](dashboard/ARCHITECTURE.md) loads organization totals and coverage independently of paginated directories. Directory search and sorting run in PostgreSQL. Findings and scan evidence use different identifiers and cursor types. The challenge endpoint returns up to 25 teams from daily snapshots and current rollups. Track read latency and response size independently of ingestion throughput.

Use UTC monthly partitions, test backups and restore drills, and inspect the default partitions before creating new ranges. The scheduled cleanup removes completed or failed jobs after 30 days and daily summaries older than 400 days in bounded batches. Raw scan and audit partitions require a separate policy. Archive and expire partitions, old request hashes and unused sessions according to your approved retention period. The [database guide](ecoscan-liquibase/ARCHITECTURE.md) lists checks.

## Optional services and trust boundaries

The dashboard exports JSON rule manifests. The CLI validates the selection against compiled and locally registered rules, and the API checks the version and sorted IDs when enforcement is enabled. Scope and pack metadata travel through synchronous and queued ingestion into scan provenance. Job acceptance precedes final validation in the worker. Legacy envelopes remain compatible until enforcement is enabled.

Measured samples are independent of annual estimates. They have their own source UUID and can include meter, time window and absolute uncertainty. Comparing two windows normalizes energy and calculated emissions to the same workload. The UI requires matching sources and boundaries and non-overlapping windows. Differences can reflect other workload changes.

[Operator tools](operations/README.md) can add unscanned repository names, generate aggregate reports, rank supplied forecast windows, preview retention and restore test archives. The pull request summary uses changed files, has read-only repository access and sends no scan telemetry by default. Deployment and release publication use separate workflows.
