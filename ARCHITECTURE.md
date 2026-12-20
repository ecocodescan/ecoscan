# EcoScan architecture

EcoScan splits analysis and shared reporting at the scan envelope. The CLI reads the checkout and produces a bounded JSON description. The API stores evidence in PostgreSQL, decides which observations can update the current repository and refreshes aggregate views in the background.

![System map. The CLI writes through Axum, the browser reads through authorized handlers and API workers process PostgreSQL jobs.](docs/images/system.svg)

[Hosting paths](#managed-pilot) · [Ingestion](#ingestion-and-consistency) · [Promotion example](#which-scan-changes-the-score) · [SCI](#measurement-contract) · [Capacity](#capacity-and-operations) · [Guide index](docs/README.md)

## Trace one finding through the system

Suppose a developer runs the scanner on `acme/payments` and a rule flags a query that loads rows just to count them. The answer to “is it fixed?” depends on which record you read.

| Step | Where to follow it | What survives |
|---|---|---|
| 1. Detect | [Scanner](ecoscan-cli/src/scanner.rs) and [scope calculation](ecoscan-cli/src/scope.rs) | A local report with rule, fingerprint and location. SQLite can keep history. Preview stops before transmission. |
| 2. Submit | [CLI client](ecoscan-cli/src/api_client.rs) and [API routes](ecoscan-api/src/api/router.rs) | A synchronous receipt or an accepted job. Retain the scan ID and, when present, the separate job ID. |
| 3. Commit | [PostgreSQL repository](ecoscan-api/src/infrastructure/postgres_repo.rs) | Each occurrence is recorded with the scan. An eligible observation also changes the repository's latest scan and current findings. |
| 4. Review | [Findings](dashboard/src/views/FindingsView.vue) | A reviewer assigns an owner using a finding ID and revision. The old scan still shows the original occurrence. |
| 5. Recheck | [Scans](dashboard/src/views/ScansView.vue) | An eligible clean scan covering that rule can resolve the current finding. A component scan alone cannot. |
| 6. Report | [PostgreSQL summaries](ecoscan-liquibase/ARCHITECTURE.md) and [dashboard store](dashboard/src/stores/telemetry.ts) | Team and organization totals catch up after the receipt. Measured energy requires its own sample. |

### Choose the deployment boundary

| Profile | Browser and scanner entry | Where data lives | Who changes the schema |
|---|---|---|---|
| [Standalone dashboard](dashboard/MOCK_DATA.md) | nginx serves a mock build. No ingestion endpoint. | Browser fixtures | No database |
| [Integrated Podman](LOCAL_SETUP.md) | Browser on 8443, native scanner on 8444 | Disposable PostgreSQL volume | One-shot Compose job |
| [Managed pilot](DEPLOYMENT_INSTRUCTIONS.md) | One public Pages origin with Render behind it | Dedicated Neon database | Reviewed Actions workflow |
| [Kubernetes](deploy/kubernetes/README.md) | TCP forwarding to nginx, private API Service | External PostgreSQL | Separate migration Job |

Across persistent profiles, keep the schema, API and both OpenAPI copies in the same reviewed revision. Apply compatible changes first, check API readiness, then release the matching UI. Existing clients can still be active during the transition.

## Managed pilot

![Hosted request path](docs/images/cloud.svg)

The public origin serves static Vue assets directly. An advanced-mode Pages Function forwards API requests to a single configured Render HTTPS origin. It strips untrusted proxy headers and adds its own origin credential. The API verifies this credential before processing ordinary application requests. User and scanner authorization still happens in Rust. The only direct unauthenticated GET handler at the Render origin is liveness. Readiness queries the database through SQLx. The edge never forwards metrics. The browser and scanner both use the public hostname.

The managed pilot explicitly accepts TLS termination at Render with HTTP inside its ingress. Native production and Podman keep the strict HTTPS listener. SQLx uses a separate TLS provider and verifies the PostgreSQL hostname in both deployment profiles. The Podman PostgreSQL server enforces the local hybrid group. The hosted database path makes no such guarantee.

GitHub Actions uses a direct Neon connection as the migration owner. The runtime role has explicit application grants and the API has no DDL startup path. A release deploys a reviewed main revision, checks that Render reports it live, checks database readiness and then uploads the matching dashboard. Schema changes must be compatible with both the running and incoming services. Free compute can sleep, so pending work survives in the database until an instance wakes. See [deployment limits and recovery](DEPLOYMENT_INSTRUCTIONS.md).

## Podman and Kubernetes data flow

![Local host ports and TLS connections between the clients, nginx, the API, Liquibase and PostgreSQL.](docs/images/local.svg)

The local Compose profile exposes nginx and the API separately on loopback. The Kubernetes base routes both web requests and CLI submissions through the HTTPS frontend. Use layer 4 ingress when the original handshake must reach nginx. Each application hop requires TLS 1.3 and X25519MLKEM768 in the supplied Podman stack. The local CA signs ordinary ECDSA certificates. The hybrid exchange protects key establishment. Certificate signatures remain classical. HTTP listeners only redirect. The optional CLI history viewer is a loopback-only HTTP tool. Use the HTTPS dashboard for shared access.

The API authenticates local JWTs against active sessions in PostgreSQL. Optional external RS256 tokens require pre-linked identities and a dedicated audience. It uses the stored subject, role and organization, rejects tenant mismatches and limits ingestion keys to write endpoints. Production requires an invitation, a native certificate or the explicit Render ingress profile, Secure cookies, verified database connections and an explicit JWT secret. The browser holds the access token in memory. Its rotating refresh credential is an HttpOnly cookie scoped to the authentication routes. Same-origin routing avoids cross-site cookie requirements.

## Verification boundaries

The [rule book](ecoscan-cli/RULEBOOK.md) contains 334 entries across 307 rule IDs. The CLI sends metadata and measurement assumptions. The API validates them against its domain model, and the exported OpenAPI schema is shared with the UI. Consumer Pact examples check the client contract. Schemathesis exercises the running provider using temporary identities and seeded data. A host-side Rust HTTP client verifies the running service over loopback with the test CA, checks its deployed schema and exercises transaction rollback. Node tests cover provisioning, tenant separation and load. Chromium tests submit a real scan and read the stored finding through the dashboard. See the [verification record](tests/RESULTS.md) for run sizes and remaining release checks.

## Local analysis scope

Vue and Podman sources are scanned on the developer or CI host. Changed, staged and affected-file scans stay local. Full traversal of a component or filtered selection can create a history-only receipt. Measurements require a separate explicit write. The CLI hashes the Git-relative root, active rules, scanner version, filters, exclusions, path redaction, suppression settings and optional pack version. SHA-256 identifies comparable inputs and provides no proof that a client executed the declared detectors. Preview suppresses both API and OTLP transmission. The optional [CLI retry queue](ecoscan-cli/ARCHITECTURE.md) holds undelivered payloads. The PostgreSQL rollup queue tracks work after ingestion. They have independent retention and recovery paths.

## Ingestion and consistency

![The direct path returns a receipt. On the queued path a worker must first complete the same transaction. Summary refresh is separate.](docs/images/delivery.svg)

| If work stops here | Durable state | How to recover |
|---|---|---|
| Network fails before acknowledgement | The server may already have committed. An enabled CLI retry queue can hold the original body. | Replay the same ID and body to the same environment. Check history before creating a different scan. |
| HTTP 202 from `/api/v1/scan-jobs` | A job is stored. Its result can still fail validation. | Check **Scans → jobs** as the submitting user or an administrator. Use the error code to distinguish a policy mismatch from a database failure. |
| HTTP 201 from `/api/v1/scans` | The receipt is committed. Promotion is recorded separately. | Read the scan by UUID. Check scope, branch and observation time before expecting a summary change. |
| Summary worker aborts | Uncommitted rollup work remains pending. | Check queue age, failures and database locks. Reposting the scan adds no useful evidence. |

### Write and refresh sequence

1. The CLI limits repository publication to nonempty full scans. It reads the working tree locally, assigns a UUID and serializes a bounded envelope. The optional metadata export carries the same scan ID as the upload. Paths, file names, locations, rules, remediation hints and Git identity can still be sensitive. Inspect exports before enabling publication for a new project.
2. The API validates the organization and bounds. Admission uses at most half the primary pool. The transaction serializes a tenant and idempotency key, hashes the typed request and returns a previous receipt for an identical retry. Changed content under the same key yields HTTP 409. The single-scan header takes precedence over `scanId`. Include unique `scanId` values for safe batch retries.
3. Each scan stores its receipt, bulk findings, current repository facts, audit entry and pending aggregation work atomically. A batch succeeds or rolls back together. Repository identity is organization plus case-insensitive repository name. Comparisons use the preceding observation for the same branch, scope, rule digest and methodology. The API checks the repository watermark separately. Only an eligible repository-wide default-branch scan can update the dashboard and resolve findings. An enforced pack limits resolution to its selected IDs. A pack used without enforcement is history-only. Older and feature scans remain in receipt history. See [observation order](ecoscan-api/ARCHITECTURE.md).
4. Each API replica can run the worker. A PostgreSQL transaction advisory lock elects one active rollup worker per organization. It reads up to 10,000 queued changes, deduplicates team and organization IDs and removes jobs only after refreshing the summaries. An aborted transaction retains the jobs. Rollups are eventually consistent. Monitor `ecoscan_oldest_rollup_seconds` and `ecoscan_rollup_failures_total`. Inspect stuck jobs before retrying a failed rollout.
5. Daily history uses the last observed values per UTC date. The UI displays observations in trailing 7, 90 and 365 day windows. There is no interpolation across gaps. Promoted repository snapshots use observation time with a receipt fallback and higher-level snapshots use refresh time. Multiple daily scans replace the snapshot and remain separately available in scan history.

## Which scan changes the score?

**Promotion** means the API chose a scan to represent a repository at the time it arrived. The receipt records that choice permanently. A later scan can supersede it. This example assumes an existing default branch of `main`, ordinary scans without a rule pack and UTC times on the same day.

![Four arrivals. The feature branch, component and late observation all stay in history. The main score remains 84.](docs/images/promotion.svg)

At 10:45 the most recently **received** scan is the oldest **observation**. Showing its score of 75 would erase the newer evidence. The API uses `observedAt` with a receipt-time fallback and permits equal timestamps in insertion order. At 11:00 a new eligible `main` scan scoring 88 would advance the repository to 88. Both 84 and 88 remain in history, while the daily repository chart has one point for that UTC date.

Three decisions explain most confusing comparisons.

- **Admission.** An enforced organization pack requires the expected version and sorted IDs. A mismatch blocks the write or fails a queued job. With enforcement off, a submitted pack is useful for a trial and remains history-only.
- **Promotion.** The repository scope, default branch and observation watermark determine eligibility after the pack check. A changed rule digest can still produce a new current score. Set `ECOSCAN_DEFAULT_BRANCH` before the first upload to a new repository. An existing registration takes precedence.
- **Comparison.** The provider selects the closest preceding observation with matching repository, branch, scope, rule digest and methodology. A digest change can therefore start a new comparison series even if the scan promotes. The dashboard also lets a person choose a compatible baseline explicitly. Check the branch and workload yourself for this manual comparison.

See [API observation ordering](ecoscan-api/ARCHITECTURE.md#observation-order-and-comparison) and the [dashboard comparison steps](dashboard/docs/user-guide.md).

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

![A measured example. 200 grams operational plus 20 grams embodied over 2,000 requests gives 110 grams per thousand.](docs/images/sci.svg)

The image uses a single measurement window. For an annual model, keep every input annual. A CLI traffic assumption of 500,000 requests per month yields 6,000,000 per year and R = 6,000. Mixing monthly traffic with annual emissions inflates the rate twelvefold.

For example, 20 kWh at 200 g/kWh plus 1 kg embodied over 5 million requests yields 1 g CO₂e per 1,000 requests. Hardware allocation uses embodied mass × reporting time / lifetime × resource share. The CLI reports operational electricity separately from a modeled total that also contains a network embodied-energy equivalent. Only the operational quantity enters O. The API verifies this product and recalculates the model's total and SCI. It weights fleet SCI by request volume using the latest modeled repository per workload. Legacy scalar-only scans lack that denominator and are excluded from the weighted rate. A zero aggregate without modeled coverage is unavailable, not evidence of carbon-free operation. Compare only matching boundaries, units, methodology and equivalent workloads. Avoid double-counting shared services or requests.

Eco-Score and the quality gate are EcoScan policy. The CLI supplies the score or the API calculates a fallback. Grade thresholds are A+ at 95, A at 85, B at 75, C at 60, D at 40 and F below 40. Unscanned repositories have grade N/A. The default dashboard gate checks score ≥ 80, SCI ≤ 1.5, zero critical issues and remediation debt ≤ 5%. Missing SCI leaves the gate pending. Configurable CLI gates can be stricter. Avoidable energy and electricity costs are estimates. The sample UI's savings equivalents and historical changes are illustrative.

## Capacity and operations

Ten thousand repositories sending one to ten scans per day generate about 0.12 to 1.16 scans per second on average. Synchronized CI bursts drive the peak. At 100,000 scans/day and 100 findings per scan there are 10 million finding rows/day. Plan retention from measured bytes per scan, indexes, WAL, replicas and backups. The [mixed workload](tests/RESULTS.md) uses ten findings per scan for the fleet and tests heavier payloads separately.

Keep a connection budget per database. With three replicas and a rolling surge of one, a 20-connection pool may need 80 connections plus migration, maintenance and operator headroom. A separate read replica adds its own pool and replication lag. Serve identity reads from the primary. Scale stateless API replicas and remeasure before introducing a queue service. Workers partition work by organization. Measure the full organization refresh and lock waits for a single very large tenant. The durable job queue supports bursts and transactional recovery.

The [dashboard](dashboard/ARCHITECTURE.md) loads organization totals and coverage independently of paginated directories. Directory search and sorting run in PostgreSQL. Findings and scan evidence use different identifiers and cursor types. The challenge endpoint returns up to 25 teams from daily snapshots and current rollups. Track read latency and response size independently of ingestion throughput.

Use UTC monthly partitions, test backups and restore drills, and inspect the default partitions before creating new ranges. The Kubernetes maintenance job removes completed or failed jobs after 30 days and daily summaries older than 400 days in bounded batches. The hosted partition workflow only previews retention. Raw scan and audit partitions require a separate policy. Archive and expire partitions, old request hashes and unused sessions according to your approved retention period. The [database guide](ecoscan-liquibase/ARCHITECTURE.md) lists checks.

## Release order

![Check a commit, build the browser package, migrate and grant, verify Render, then publish Pages.](docs/images/release.svg)

The [release workflow](.github/workflows/deploy.yml) builds the UI before database changes and publishes it only after API verification. A failure between those steps can leave a newer schema behind an older client. Maintain compatibility until rollback is no longer needed. See [recovery decisions](DEPLOYMENT_INSTRUCTIONS.md#10-operate-recover-and-scale).

## Optional services and trust boundaries

The dashboard exports JSON rule manifests. The CLI validates the selection against compiled and locally registered rules, and the API checks the version and sorted IDs when enforcement is enabled. Scope and pack metadata travel through synchronous and queued ingestion into scan provenance. Job acceptance precedes final validation in the worker. Legacy envelopes remain compatible until enforcement is enabled.

Measured samples are independent of annual estimates. They have their own source UUID and can include meter, time window and absolute uncertainty. Comparing two windows normalizes energy and calculated emissions to the same workload. The UI requires matching sources and boundaries and non-overlapping windows. Differences can reflect other workload changes.

[Operator tools](operations/README.md) can add unscanned repository names, generate aggregate reports, rank supplied forecast windows, preview retention and restore test archives. The pull request summary uses changed files, has read-only repository access and sends no scan telemetry by default. Deployment and release publication use separate workflows.
