# Ecoscan

![Ecoscan. Review code locally and compare findings and carbon intensity across repositories.](docs/images/ecoscan.svg)

Ecoscan scans source code for patterns that can waste compute, memory or network resources. A Rust CLI points to the relevant lines and suggests changes. Publish a scan to keep its evidence, assign work in the Vue dashboard and see whether a later scan still finds the problem.

**A finding is a lead to investigate.** The scanner estimates annual energy and emissions from workload assumptions. Use comparable measurements to check whether a change actually saved energy.

[Local setup](LOCAL_SETUP.md) · [Architecture](ARCHITECTURE.md) · [Dashboard tour](dashboard/docs/user-guide.md) · [Deployment](DEPLOYMENT_INSTRUCTIONS.md) · [All guides](docs/README.md)

## Pick a starting point

Run commands from the repository root. Choose one path. They work independently.

| Goal | What you need | What you will see |
|---|---|---|
| [Inspect code locally](#inspect-code-locally) | Git, Rust 1.94 or newer, Cargo and native build tools | JSON with rule IDs, locations, scope and a carbon model |
| [Explore the dashboard](#explore-the-dashboard) | Podman, Compose and a compatible browser | A sample organization with 28 teams and 61 repositories |
| [Follow a real upload](#follow-a-real-upload) | Both toolsets, Bash and OpenSSL | A fresh local database with a scan receipt |
| [Deploy a persistent service](DEPLOYMENT_INSTRUCTIONS.md) | Reviewed release, database owner and hosting credentials | A controlled migration, API rollout and frontend release |

> [!WARNING]
> Root `./install.sh up` and `./install.sh e2e` **delete the previous local database volume**. Standalone API and Liquibase installers wipe their own volumes on startup and shutdown. Keep these installers away from persistent environments. Stop one profile before starting another.

## Inspect code locally

Build the scanner and run a small example before scanning a whole checkout. The bundled files deliberately contain examples of five advisory checks.

```sh
cargo build --manifest-path ecoscan-cli/Cargo.toml --release --locked
scanner=ecoscan-cli/target/release/ecoscan
"$scanner" rules verify
"$scanner" rules explain ES-PY-21
"$scanner" scan ecoscan-cli/tests/fixtures --metadata-preview \
  --redact-paths --redact-git \
  --rule ES-HTML-01,ES-JS-06,ES-PY-21,ES-PY-22,ES-PY-23
```

The [registry check](ecoscan-cli/RULEBOOK.md#rule-count-summary-by-framework) reports **334 catalog entries, 307 distinct rule IDs and 78 native example pairs**. Some IDs cover several languages. In the preview, look for `ES-PY-21` in `findings`. It flags code that may load a whole Django query result just to count rows. If the caller only needs the count, consider `count()`. If the caller also visits every row, measure the queries before changing it.

Now compare the same codebase at two different scopes.

```sh
"$scanner" scan . --metadata-preview --redact-paths --redact-git
"$scanner" scan dashboard --metadata-preview --redact-paths --redact-git
```

| Field | How to read it |
|---|---|
| `scanScope` | In this Git checkout the first run normally says `repository`. The second starts with `component:` and uses a hashed path. It cannot close findings elsewhere. |
| `rulesetVersion` | A digest of analysis inputs. Compare like scopes and rule selections when interpreting changes. |
| `coveragePercentage` | How many discovered files the CLI analyzed. This differs from the dashboard's count of scanned repositories. |
| `scanId` | Identifies this submission. Starting a fresh scan generates a different ID. |
| `carbonModel` | Inspect profile, annual traffic and grid intensity before using the estimate. |

Preview skips history, API delivery and OTLP export. Ordinary scans can publish through environment settings. Review the organization, repository name and suggested fixes even when paths and Git details are redacted. See [CLI commands](ecoscan-cli/README.md), [rule examples](ecoscan-cli/RULEBOOK.md) and [scope selection](ecoscan-cli/src/scope.rs).

## Explore the dashboard

```sh
VITE_MOCK_PROFILE=standard ./dashboard/install.sh up
```

Open [localhost:8443](https://localhost:8443) and check the **Live with Mock Data** badge. Use the [local certificate instructions](LOCAL_SETUP.md#prepare-a-workstation) if the browser cannot establish a trusted connection.

![The standard mock overview shows 61 of 61 repositories scanned and 12 critical findings.](docs/images/overview.png)

All 61 sample repositories have coverage, yet 12 critical findings remain. Choose **Failed quality gates** to see which repositories need attention. Then open **Repositories**, search for `acme/payment-gateway` and select **View Repo**. The [guided walkthrough](dashboard/docs/user-guide.md) explains the four gate conditions, how to review a finding and how to compare two scans.

Changes in this mode are temporary. Stop with `./dashboard/install.sh down`. To demonstrate 25 teams and 50 repositories, select `VITE_MOCK_PROFILE=demo` on startup. See [all six datasets](dashboard/MOCK_DATA.md).

## Follow a real upload

**Use a disposable checkout and database.** The following command resets the integrated stack, applies migrations and sends one fixture scan. For an empty start use `./install.sh up` instead.

```sh
./install.sh e2e
./install.sh status
./install.sh logs e2e
```

1. Look for `SSL=on`, initial team and repository counts of `0,0`, then team, repository and scan counts of `1,1,1`. A successful Liquibase container exits.
2. Open [the dashboard](https://localhost:8443). Register the first local account in `acme` before running tests. It becomes the local administrator. API mode has no mock badge.
3. Open **Scans → history** and select the receipt. The fixture is a subdirectory in this checkout. Its component scan can create an inventory row while leaving the default branch unscanned. Check **scope** and **promotion** before expecting a score.
4. To add another receipt without resetting, run `./install.sh cli ./ecoscan-cli/tests/fixtures --requests 500000`. The wrapper uses a sample cloud profile and monthly traffic. For a real project review its metadata first and configure its actual default branch, team, workload and [publisher credentials](ecoscan-cli/README.md#publishing-a-branch).
5. Stop with `./install.sh down`. The next root start resets the volume. See [startup checks and recovery](LOCAL_SETUP.md) for ports, certificate trust and log locations.

## How the pieces fit together

![The CLI and browser reach different local ports. Both use Rust to access PostgreSQL. Liquibase installs the schema.](docs/images/local.svg)

| Component | Responsibility | Next read |
|---|---|---|
| [Rust scanner](ecoscan-cli/README.md) | Discover files, run rules, calculate indicators and optionally send metadata | [Scoring, storage and delivery](ecoscan-cli/ARCHITECTURE.md) |
| [Rust API](ecoscan-api/README.md) | Authenticate users and publishers, accept scans and serve reports | [Transactions and workers](ecoscan-api/ARCHITECTURE.md) |
| [Liquibase](ecoscan-liquibase/README.md) | Apply versioned PostgreSQL changes before starting the API | [Partitions and recovery](ecoscan-liquibase/ARCHITECTURE.md) |
| [Vue dashboard](dashboard/README.md) | Present evidence, review work, policy and measured samples | [State and requests](dashboard/ARCHITECTURE.md) |

The [platform architecture](ARCHITECTURE.md) follows the write from upload through promotion to team totals. It also explains why a completed job, a passing gate and a reduction in measured emissions are three different outcomes.

## Verify and operate

See the [managed deployment security review](deploy/cloud/SECURITY.md) for the TLS boundaries, certificate inventory, release evidence and outstanding production risks. Use the [Infisical runbook](deploy/cloud/INFISICAL.md) for secret sync and rotation.

- **Check a change.** With Rust, Node 26 and npm, run `bash tests/check.sh`. This installs locked dashboard packages, checks both Rust crates and OpenAPI copies, builds the dashboard and runs browser-independent tests, Pact and npm audit. See [shared CI](.github/workflows/ci.yml).
- **Exercise the whole application.** On a running disposable integrated stack, run `EXAMPLES=20 bash tests/live.sh` after the shared checks. It creates accounts, keys and scans. See [individual tests and load profiles](tests/README.md) and [dated results](tests/RESULTS.md).
- **Prepare a release.** The [managed pilot](DEPLOYMENT_INSTRUCTIONS.md) uses Cloudflare Pages, Render and Neon. The [Kubernetes base](deploy/kubernetes/README.md) uses nginx and an external PostgreSQL service. Apply compatible migrations and grants before switching APIs, then publish the UI and upgrade scanners.
- **Manage a fleet.** [Administrators](dashboard/docs/administration.md) can issue scoped keys and test a rule pack before enforcement. [Operators](operations/README.md) can inventory repositories, run reports, plan flexible workloads and rehearse restoration.
