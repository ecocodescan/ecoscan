# Running Ecoscan verification

The root GitHub workflow invokes `tests/check.sh` on Linux. It includes [offline Pages routing cases](../dashboard/cloudflare/edge.test.mjs) for host checks, token handling, cookies and redirects. Database-backed suites, browser runs and scale exercises are separate disposable-environment checks. Never target a shared database with test credentials.

![Source, live database, generated contract, browser and workload checks validate different boundaries.](../docs/images/verification.svg)

[Local runbook](../LOCAL_SETUP.md) · [Deployment instructions](../DEPLOYMENT_INSTRUCTIONS.md)

Start in the workspace root. The offline API suites need Cargo and the locked dependencies. Browser tests use the project's Podman Chromium image. Installers intentionally clear local test data. Keep them away from persistent deployments.

## Choose a suite by the change

| You changed | Run first | Then verify |
|---|---|---|
| Detector, rule documentation or filtering | [Native CLI checks](#native-cli-verification) and `rules verify` | Regenerate the browser catalog and review example pairs. |
| JSON shape or route | Rust provider contracts and both OpenAPI copies | Dashboard operation tests, Pact and live HTTP cases |
| Migration or worker | Apply the full changelog on a disposable database | Check partition bounds, idempotency, worker completion and rollup drain. |
| Login, navigation or role controls | Dashboard unit and component tests | Browser persistence and live authorization with a separate account |
| Ingestion performance | Correctness checks on the same revision | [Mixed load](#mixed-load) with representative payloads and independent read timings |

## Local checks

```sh
bash tests/check.sh
cargo test --locked --manifest-path ecoscan-api/Cargo.toml --lib
cargo test --locked --manifest-path ecoscan-api/Cargo.toml --test contract
```

The first command installs the locked dashboard packages and runs the local checks, including the Pact mock server. The other commands isolate the Rust unit and provider suites. Run `bash ecoscan-api/scripts/export-oas.sh` after intentional contract changes, then review both YAML copies.

## Live checks

Use the integrated stack started with `./install.sh up`. **That command resets the local database.** Register your own test administrator first if you need to retain control of the default organization. Otherwise the first account created by a test can become the bootstrap administrator.

```sh
EXAMPLES=20 bash tests/live.sh
```

The runner leaves the stack running. It verifies partition creation twice and rolls that transaction back. Generated users, keys and scans persist until the next installer reset. Do not include credentials, raw failing requests or browser traces in public reports.

| Individual command | What it checks |
|---|---|
| `node --env-file=.env tests/federation.mjs` | A temporary Podman API accepts only signed, unexpired RS256 access tokens with the expected audience, issuer, scope and a provisioned subject. Uses the workspace stack and an ephemeral local issuer. |
| `cargo test --locked --manifest-path ecoscan-api/Cargo.toml --test live_http -- --ignored --test-threads=2` | Real HTTPS, database reads and writes, response types, deployed OpenAPI and secure sessions |
| `node --env-file=.env tests/stack.mjs --provision` | One-use invitations, authorization, tenant separation, Pub/Sub, paging, history and idempotency |
| `bash ecoscan-api/scripts/fuzz-schemathesis.sh` | Generated consumer Pact examples if present, then successful controls and fuzzing for all operations |
| `bash dashboard/scripts/test-browser.sh api` | Real login, failure recovery, read-only permissions and stored findings |
| `bash dashboard/scripts/test-browser.sh mock` | Standalone demo, mobile viewport, search, sorting, navigation and accessibility |
| `bash dashboard/scripts/test-browser.sh ct` | Isolated Vue components in Chromium |

For a separate checkout of the disposable stack, provide an absolute `ECOSCAN_TEST_ROOT` containing `.env` and `.ecoscan-certs`. Set `ECOSCAN_NETWORK` to its Podman network. The local service names must remain `ecoscan-db`, `ecoscan-api` and `ecoscan-frontend`. The Rust client always targets `127.0.0.1`, defaults to port 8444 and trusts the public CA in that directory. It does not follow redirects or use an HTTP proxy.

If a schema case fails, retain the seed and repeat the same `EXAMPLES` value with `--seed` as described in the [API guide](../ecoscan-api/README.md). Temporary identities change on every run. The [verification record](RESULTS.md) separates local test counts from workload measurements and deployment checks.

### Diagnose a failure before resetting

The [live runner](live.sh) stops at the first failing command. Keep the disposable stack running while isolating that stage. A new `up` can erase the records needed to explain the failure.

1. **Database.** Inspect the first SQL error and applied changelog. The [partition test](../ecoscan-liquibase/scripts/verify.sql) runs in a transaction, unlike the subsequent application writes.
2. **Rust or Node.** Confirm the active root, organization, port and public CA. A separate `ECOSCAN_TEST_ROOT` skips the default federation step in the combined script.
3. **Contracts.** Verify both YAML exports and refresh the consumer Pact. Preserve the seed, example count, operation and status without publishing request bodies.
4. **Browser.** Compare `api` with `mock`. An isolated mock pass points toward session, network or persistence differences. Inspect the first failing step before changing timeouts.

## Native CLI verification

From `ecoscan-cli`, run the following checks. The delivery suite uses a loopback listener and a temporary TLS identity. It needs no live API, account or database.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --no-fail-fast
cargo run --locked -- rules verify
cargo test --release --locked --test scale -- --ignored --nocapture
```

The scale test creates up to 100,000 temporary one-line Rust modules. It times the scanner with four workers and caching disabled, checks that every file was read and verifies one orphan-module finding per file. The printed durations exclude fixture creation and cleanup. This test does not measure API throughput or concurrent repositories.

## Mixed load

Run `bash tests/load-matrix.sh` after the browser checks. It provisions a separate local test organization per profile, rotates through simulated repositories, checks final dashboard and coverage counts and revokes its publisher key on success. It submits scans with 10, 1,000 and 10,000 findings while sampling overview and health requests. Set `FULL_FLEET=1` to add 100,000 scans across 10,000 repositories and 1,000 teams. Plan storage for findings and indexes first. Set `P95_MS` for an optional per-profile latency threshold. Results include TLS and API times and exclude asynchronous rollup completion.

The extended live suite covers queued idempotency, branch watermarks, equal-count replacements, conflicting reviews, measured SCI, scope restrictions, key rotation, budgets and policy overrides. The Schemathesis runner includes linked scan, job and result reads. Use `TRACE_CONTRACT=1` to record operation names, generation modes and status codes without printing request credentials.

### Read a load result

The [matrix](load-matrix.sh) first submits 500 scans with 10 findings each, then 50 with 1,000 and five with 10,000. The last two runs both produce 50,000 finding occurrences, but their request counts and worker counts differ. Compare write percentiles alongside payload size and read pressure. A fast acknowledgement does not describe the time until an organization total is current.

For a custom disposable run from the repository root, the following example submits 100 scans across ten repositories. It samples a read every five writes.

```sh
SCANS=100 WORKERS=2 REPOS=10 TEAMS=2 FINDINGS=10 READ_EVERY=5 \
  node --env-file=.env tests/stack.mjs --load --provision
```

Record revision, CPU and memory allocation, starting database size, worker count, read cadence, errors, final counts and remaining rollup jobs. Keep these measurements separate from the [historical results](RESULTS.md).
