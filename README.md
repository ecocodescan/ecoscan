# EcoScan

This repository contains the CLI, API, database migrations and dashboard. Start with the local guide for isolated services, the 25-team demo and the integrated flow.

![Local Podman integration](docs/images/local.svg)

[Deployment instructions](DEPLOYMENT_INSTRUCTIONS.md)

[Local setup and end-to-end runbook](LOCAL_SETUP.md) · [Shared GitHub checks](.github/workflows/ci.yml)

Scan an application locally, review the metadata, and follow its sustainability indicators in a Vue dashboard. The Rust CLI runs on the developer or CI machine. Podman runs nginx, the async Rust API, PostgreSQL and a one-shot Liquibase migration.

**Local installs are disposable.** Running `./install.sh` alone prints help. Running `./install.sh up` or `./install.sh e2e` intentionally drops this Compose project's database volume before starting. The standalone database and API installers also reset their own volumes. Never point an installer at a persistent environment.

## Scan without starting the stack

From the repository root, run the following in a shell with Rust installed.

```sh
cargo build --manifest-path ecoscan-cli/Cargo.toml --release --locked
ecoscan-cli/target/release/ecoscan rules verify
ecoscan-cli/target/release/ecoscan scan . --metadata-preview
ecoscan-cli/target/release/ecoscan scan dashboard --metadata-preview
```

Check `scanScope` and `rulesetVersion` before uploading. The first preview represents the repository. The second represents the dashboard component. A narrower scan has its own history and cannot close repository-wide findings. Upgrade the API before the CLI. Old publishers that omit scope still imply a repository-wide scan unless rule enforcement is enabled.

| Task | Where to start |
| --- | --- |
| Install or upgrade the scanner | [CLI installer](ecoscan-cli/install.sh) and [release builds](.github/workflows/cli-release.yml). Use the source build until a tagged binary exists. |
| Roll out an organization rule pack | Save and download it in Governance. Test `--rule-pack ecoscan-rules.json --metadata-preview` before enabling enforcement. |
| Track a delivery | Use `scan . --async-upload` with the API configured. Check the returned job ID under Scans. |
| Invite users or reset a password | [Administration](dashboard/docs/administration.md) issues single-use codes for regular accounts. |
| Review evidence | Compare compatible scans, inspect grouped occurrences and record measured windows under Sustainability. |
| Manage the fleet | [Operations](operations/README.md) covers optional alerts, reports, GitHub inventory, workload timing and restore drills. |

## Hosting

The managed pilot uses **Cloudflare Pages → Render → Neon**. The [release workflow](.github/workflows/deploy.yml) runs on manual dispatch for a reviewed main commit. Use the [setup and recovery guide](DEPLOYMENT_INSTRUCTIONS.md) before enabling it. The free profile has cold starts, limited storage and a managed TLS boundary. Keep the [Kubernetes profile](deploy/kubernetes/README.md) for environments controlling their own TLS listeners.

![Cloudflare, Render and Neon](docs/images/cloud.svg)

## Run the stack

Use Bash, OpenSSL, a running Podman machine with a Compose provider, and a native EcoScan binary or Rust with Cargo and a C toolchain to build it. The machine needs registry access on a cold build. Run from this directory. On Windows use a Linux shell with a working Podman connection, or run the released Windows scanner directly.

```sh
./install.sh up
# Or start fresh and scan the bundled test project
./install.sh e2e
./install.sh status
./install.sh cli /absolute/path/to/project --requests 500000
./install.sh logs api
./install.sh down
```

Open [the dashboard](https://localhost:8443) and register in `acme`. Trust the local public CA at `.ecoscan-certs/ca/ecoscan-root-ca.crt` only on the test device. Keep its signing key private. Clients require TLS 1.3 and hybrid X25519MLKEM768 support. Use [API readiness](https://localhost:8444/readyz) and [OpenAPI](https://localhost:8444/api/v1/openapi.yaml) to inspect the service. PostgreSQL listens on loopback port 5432. Run `./install.sh prepare` to create local secrets and certificates without starting services.

The first local account in the configured default organization becomes its administrator. Later accounts are developers unless invited. Use the local metadata upload key in `.env` only for local tests. The CLI wrapper selects a sample deployment profile. For a real workload use the [CLI instructions](ecoscan-cli/README.md) to supply the profile, monthly traffic and destination.

## Choose an individual module

Stop the integrated stack before using the same ports independently.

| Module | Command from this directory | Expected result |
|---|---|---|
| [CLI](ecoscan-cli/README.md) | `cd ecoscan-cli && ./install.sh --yes --build-from-source` | Native executable in `~/.local/bin` |
| [Dashboard](dashboard/README.md) | `./dashboard/install.sh up` | Six standalone profiles, default 28 teams and 61 repositories |
| [API](ecoscan-api/README.md) | `./ecoscan-api/install.sh up` | HTTPS API and empty migrated database |
| [Liquibase](ecoscan-liquibase/README.md) | `./ecoscan-liquibase/install.sh up` | Empty schema in PostgreSQL 19 |

An integrated installation starts with no sample records. Missing history stays empty. The browser can only display data returned by the authenticated API.

## Review code and metadata locally

EcoScan includes **334 catalog entries across 307 distinct rule IDs**. The dashboard shows distinct IDs because a rule can have multiple language variants. Five built-in advisory checks cover font preloads, synchronous browser requests, Django counts and existence tests, and Parquet compression. See the [CLI examples](ecoscan-cli/README.md#five-built-in-advisory-checks) and [public guidance](ecoscan-cli/RULEBOOK.md#public-guidance-and-detector-limits).

From `ecoscan-cli`, run `cargo build --release --locked` followed by `target/release/ecoscan rules verify` and `target/release/ecoscan scan ../dashboard/src --coverage --no-history`. The analyzer now understands Vue single-file components and Podman Containerfiles. Use `target/release/ecoscan scan . --metadata-preview --redact-paths --redact-git` to inspect the ingestion body without publishing. See the [CLI guide](ecoscan-cli/README.md) for policy packs, component history, explicit SCI inputs and retry handling.

## Verification and deployment

Run these commands from the workspace root. Use Rust, Node 26 and npm on the host. The server, database, migrations and Chromium run in Podman.

| Command | Scope |
|---|---|
| `bash tests/check.sh` | Formatting, lint, local Rust tests, OpenAPI drift, Pages proxy tests, Vue build, unit tests and Pact generation |
| `cargo test --locked --manifest-path ecoscan-api/Cargo.toml --test contract` | Provider contract checks without a running database |
| `cargo test --locked --manifest-path ecoscan-api/Cargo.toml --test live_http -- --ignored --test-threads=2` | Rust HTTP tests against the local integrated stack |
| `EXAMPLES=20 bash tests/live.sh` | Partition checks, Rust and Node live tests, Pact schema verification, Schemathesis, Playwright E2E, accessibility and components |

**Use a disposable integrated installation for live tests.** Run `tests/check.sh` first to generate the Pact file. The live suites use `podman exec` and create accounts, teams, API keys and scans. They check UTC partition boundaries inside a transaction that rolls back. Schemathesis warnings fail the suite. Set `EXAMPLES=40` for a larger run. See the [test guide](tests/README.md) for environment overrides and individual checks.

```sh
# A repeatable write workload, with an optional latency ceiling
SCANS=100000 REPOS=10000 TEAMS=1000 WORKERS=10 FINDINGS=10 P95_MS=250 \
  node --env-file=.env tests/stack.mjs --load
```

Read [architecture and SCI](ARCHITECTURE.md), [verification results](tests/RESULTS.md) and the [provider-neutral deployment guide](deploy/kubernetes/README.md). The Kubernetes example uses separate credentials and preserves the database.

## Operating a fleet

Use [the API guide](ecoscan-api/README.md) for queued ingestion, repository coverage, finding reviews, SCI inputs, budgets and policy controls. A new repository defaults to its first reported branch unless the publisher sets `ECOSCAN_DEFAULT_BRANCH`. The dashboard reports default-branch coverage independently of the quality gate in API mode. Only the latest eligible repository scan on the default branch updates the score.

The local installer reset is intentional. Use [the Kubernetes profile](deploy/kubernetes/README.md) for persistent environments. Apply Liquibase through migration 010 before switching API replicas. Run [the mixed workload](tests/load-matrix.sh) on a disposable installation.

## Engineering workspace

Open the [dashboard guide](dashboard/docs/user-guide.md) for finding reviews, scan comparisons, SCI, goals, governance and reports. Use [mock profiles](dashboard/MOCK_DATA.md) to choose a fixture and [dashboard validation](dashboard/TESTING.md) for the pending suites. The integrated installer keeps its deliberate local reset behavior.
