# Ecoscan verification record

Use the dates to match an observation to its workload. The [test guide](README.md) contains reproduction commands. This record preserves previous runs, including counts from older rule catalogs and API schemas.

| Question | Evidence to consult | Limit |
|---|---|---|
| Were accounts, scoped scans and measurement windows exercised together? | [15 December checks](#scope-and-fleet-update-verification) | Local browser and API environment |
| What happened with large payloads and concurrent reads? | [14 December mixed workloads](#mixed-read-and-write-workload-on-14-december) | Worker counts and request counts varied |
| How did the CLI handle 100,000 files? | [CLI scale run](#cli-extension-verification-on-14-december-2026) | Generated one-line modules with caching disabled |
| How fast was the earlier write-only trial? | [13 December workload](#local-write-workload-from-13-december) | Excludes aggregate refresh and concurrent read pressure |

## Scope and fleet update verification

On 15 December 2026, local verification used the locked Rust crates, Node 26, Chromium, a fresh PostgreSQL 19 container and the API over loopback TLS. The workspace check passed. The isolated test run applied all 10 changesets, exercised the recovery and manifest checks with a dedicated administrator invitation, and passed 12 live HTTP tests. The browser run used the temporary API behind a Vite HTTPS proxy. All 10 integrated cases passed, including a persisted scan, review, occurrence comparison and measured window. The mock suite passed 36 browser and accessibility cases and 16 component cases. The final unit suite passed 53 tests, and Pact passed 29 cases.

The explicit CLI scale test reached 100,000 generated Rust files. A synthetic inventory import, read-only retention preview and custom archive restore completed on disposable databases. The source tests do not certify release binaries for every platform, a hosted rollout, an external identity provider, a production backup or delivery to external recipients.

## Earlier profile results

The following records describe earlier runs. Their workload timings belong to the specific configurations listed.


13–14 December 2026 · Apple Silicon host · isolated local Podman VM · PostgreSQL 19

## API and fleet verification on 14 December 2026

| Check | Result |
|---|---|
| Rust | API formatting and Clippy passed with warnings denied. 37 unit tests, 5 provider contracts and 11 live reqwest tests passed. |
| Database | 001–008 applied from empty. Upgrade 009 applied to that installation. The UTC partition and bounded maintenance checks passed and rolled back their changes. |
| Identity and tenant controls | Node tests passed for invited roles, default privileges, scoped and rotated keys, revocation, policy overrides and target totals. A separate local RS256 issuer test verified issuer, audience, scope, expiration, subject linkage and unlinking. |
| CLI | The Mac host build passed 109 active tests. A fresh release uploaded fixture metadata over verified hybrid TLS and a repeated scan ID returned the original receipt. |
| UI | Production build and 33 unit tests passed. 15 Pact consumer interactions passed and all 15 were checked against OpenAPI. Chromium passed 13 component, 21 mock and 11 live dashboard tests. |
| Schemathesis | All 56 operations passed with examples, fuzzing and stateful testing. All three runs had zero warnings with warnings configured to fail the suite. Coverage generation was disabled. |
| Deployment | Kustomize rendered two Services, two Deployments, two NetworkPolicies, a maintenance CronJob, two disruption budgets and a CPU autoscaler. No cluster rollout was performed. |

The first expanded fuzz run exposed a duplicate team member ID after trimming. The API now returns 422 before issuing a bulk insert. Valid review transitions restore a resolved test finding and re-read its revision. Session setup respects throttling. The corrected run generated 1,812 cases with 30 examples per operation and seed `308369584675947412912530234533823940636`. A second run generated 1,239 cases with 20 examples and seed `257097961173207592953967886140057410738`. The combined runner generated 1,219 additional cases with seed `249051917724604476262541507371646365162`. The first run traversed 7 of 52 explicit and inferred links. These tests do not exhaust every sequence.

## Mixed read and write workload on 14 December

Run `FULL_FLEET=1 bash tests/load-matrix.sh` on a disposable Podman stack. Each profile creates a separate organization. The client uses a database-issued key for writes and user JWTs for reads. Read requests alternate between overview and the first 100 health records. Times are client measurements over verified TLS. Throughput includes the time spent on the intervening reads. There were no 429 retries in these four runs.

| Scans | Findings per scan | Workers | Reads | Scans/s | Write p50 | Write p95 | Write p99 | Read p95 |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 500 | 10 | 8 | 100 | 695.25 | 10 ms | 20 ms | 46 ms | 6 ms |
| 50 | 1,000 | 4 | 25 | 71.76 | 50 ms | 69 ms | 118 ms | 7 ms |
| 5 | 10,000 | 2 | 5 | 4.14 | 418 ms | 806 ms | 806 ms | 6 ms |
| 100,000 | 10 | 16 | 10,000 | 541.25 | 20 ms | 83 ms | 172 ms | 28 ms |

![Write p95 was 20 ms, 69 ms and 806 ms in three local profiles with different finding counts, workers and sample sizes.](../docs/images/latency.svg)

The chart visualizes the first three rows. The final two plotted profiles each submitted 50,000 findings in total, split across 50 and five requests respectively. The 806 ms value describes only five requests. Use the table for exact counts and read timings. The fleet run in the fourth row exercised a different concurrency level.

The largest profile submitted ten scans per repository. A subsequent database query confirmed 1,000 teams, 10,000 repositories, 100,000 scans, 1,000,000 stored findings, 100,000 distinct current finding records and zero pending rollups for that organization. The 10,000 reads were distributed over the run across 16 workers. Other verification traffic shared the host. The largest-payload profile is a five-request smoke test. The previous write-only results below used different workloads and software. Neither establishes a production service level, sustained capacity or recovery behavior.

## CLI extension verification on 14 December 2026

The native macOS ARM64 release build passed formatting, Clippy with warnings denied, and 109 default tests. These comprise 65 unit tests, 30 existing integration tests, 13 extension tests and one loopback delivery test. The latter used a temporary certificate, TLS 1.3 and X25519MLKEM768. It simulated three HTTP 503 responses, verified identical request bytes and scan ID on replay, returned HTTP 201 and checked that a subsequent HTTP 403 stayed out of the queue. A separate migration smoke test preserved scan history across a simulated SQLite v6 to v7 upgrade.

The [rule book](../ecoscan-cli/RULEBOOK.md) contains 329 entries, 302 distinct IDs and 73 new in-progress checks with paired examples. Three legacy IDs are listed for reference only. Native scans covered 43 of 43 dashboard source files including 31 Vue components, 36 API source files, 55 CLI source files and the Playwright Containerfile. These scans examined local files with caching and history disabled. No live deployment was changed.

The separate [scale test](../ecoscan-cli/tests/scale.rs) passed with four workers, no cache and one expected orphan finding per generated Rust file. On the final release run the scanner took 44 ms for 1,000 files, 162 ms for 10,000 and 3.72 s for 100,000. An earlier run took 2.76 s for 100,000. File creation and cleanup are outside these timings. These one-line inputs exercise discovery, parsing, finding generation and sorting. They do not establish capacity for concurrent CI clients or API ingestion. The 100,000-file report exceeded the API finding limit and stayed local.

Cross-platform release packaging remains deferred. The following earlier stack verification is retained for context.

## Checks completed before the CLI extension

| Check | Observed result |
|---|---|
| Rust formatting and Clippy with warnings denied | Both crates passed |
| CLI unit and integration tests | 62 unit and 30 integration tests passed |
| Rust API | 34 unit tests including OpenAPI drift, 4 offline contract tests and 8 live HTTP tests passed |
| Dashboard production build, type checking and Vitest | Passed, 32 unit tests |
| Pact consumer and provider schema checks | 14 interactions produced and 14 checked against the exported API including request parameters and bearer headers |
| Playwright Chromium | 11 component, 21 standalone E2E and 10 integrated E2E passed. Standalone includes axe checks and a mobile viewport. |
| Schemathesis 4.35.3 | All 27 operations passed. A clean stack passed 922 cases, the regression seed passed 751 and the combined runner passed 511. Zero warnings on these runs. |
| PostgreSQL migrations | All seven applied from empty. Migration 007 also ran on a populated database and a second update applied zero changes. The partition test verified 32 UTC ranges from a non-UTC session. |
| Installers | Standalone UI, API, database and local native installation passed in temporary directories. The combined installer confirmed a blank start and exactly one scan after the bundled fixture. |
| Transport | Test CA verified by CLI, Node, Python, Java, nginx and the Rust service. The database reported TLS 1.3 on all 15 SSL connections sampled. The configured server groups require X25519MLKEM768. |
| Recovery | Replaced the API container without restarting the browser proxy. The live tests and browser login still passed. |
| Package advisories | npm audit found zero vulnerabilities. The RustSec snapshot contained 1,641 advisories and reported no vulnerabilities in either lockfile. |
| Packaging | An earlier macOS ARM64 archive passed checksum and minimal-environment smoke tests. It predates the latest rule changes. Cross-platform packaging and target runtime verification are paused. |
| Deployment manifests | Kustomize rendered two Services, two Deployments, two NetworkPolicies and a partition CronJob. The independent migration Job is applied before the base. |

The live tests additionally covered spoofed identity rejection, cross-tenant writes, one-use invitation binding, developer access restrictions, scoped CI keys, JWT and refresh revocation, CORS rejection, SCI validation, duplicate requests in parallel, changed-content conflicts, batch replay, pagination, history and CLI metadata replay.

The Rust client verifies health, response headers, CORS preflight, error serialization, protected reads, refresh rotation, logout, concurrent receipt replay, SCI recomputation, batch rollback and both deployed OpenAPI formats. The browser suite writes a scan through the HTTPS proxy, searches for it, opens its detail page and checks the gate and finding after reload.

The Schemathesis regression run used seed `32574034811223413825161697192356523974` with `EXAMPLES=30`. The failing input was a team member role outside the documented character set. The API now rejects it at write time. Successful control examples and generated positive and negative cases run with `warnings.fail-on = true`. Coverage and stateful phases were disabled. The Pact check validates examples against the provider schema. Full broker replay remains outside this run.

## Local write workload from 13 December

Run after a disposable install from the workspace root.

```sh
SCANS=100000 WORKERS=10 REPOS=10000 TEAMS=1000 FINDINGS=10 \
  node --env-file=.env tests/stack.mjs --load
```

The client uses ten workers and persistent verified TLS connections to the API. It submits ten revisions to each of 10,000 repository identities across 1,000 teams. Each scan has ten lightweight findings and a modeled carbon boundary. Failed responses stop the run. The timer measures scan submission and commit, excluding asynchronous aggregation. The rows below are separate trials under different cache and data conditions.

| Trial | Scans/s | p50 | p95 | p99 | Pending jobs at +4 s |
|---|---:|---:|---:|---:|---:|
| First 100,000 scans, worker batch 1,000 | 1,763 | 5 ms | 11 ms | 22 ms | 29,000 |
| Repeat on populated database, batch 10,000 | 1,953 | 5 ms | 10 ms | 21 ms | 0 |
| Final image, batch 10,000 | 2,089 | 5 ms | 10 ms | 17 ms | 0 |

For the final trial PostgreSQL returned 1,000 distinct workload teams, 10,000 workload repositories, 100,000 workload scans and a sum of 1,000,000 findings. The database including other test traffic contained 100,013 scans, 1,000,102 stored findings and occupied about 617 MB. This is a short write benchmark. It does not measure sustained production capacity, storage over a year, large payloads, high-latency networks, failover, browser concurrency or real electricity usage.

## Remaining release gates

Run native CI on Intel macOS, Linux and Windows, sign and publish artifacts to the organization's distribution endpoint, scan built images, and verify provider-specific TLS, secret management, backup restoration and network policy in staging. Test representative real-world traffic distributions and long-running read/write concurrency before choosing production quotas.
