# Run EcoScan locally

![Local services and integration paths](docs/images/local.svg)

Use a disposable worktree with no production variables exported. Run commands from the directory containing this file. **Each root start, including `e2e`, resets the local database.** The standalone API and database installers reset their own databases on both startup and shutdown. Stop one profile before starting another. The root and standalone profiles can share ports, certificates and container names.

## Choose a path before starting

| What you want to learn | First command from the root | Evidence of success |
|---|---|---|
| Which rules fire | [Build the native CLI](#native-cli-without-a-server) | A JSON preview without a server |
| How to navigate | `VITE_MOCK_PROFILE=demo ./dashboard/install.sh up` | Mock badge, 25 teams and 50 repositories |
| Whether migrations work | `./ecoscan-liquibase/install.sh up` | Successful one-shot job and a running database |
| Whether Rust can use the schema | `./ecoscan-api/install.sh up` | `/readyz` returns `ready` |
| Whether upload and persistence work | `./install.sh e2e` | One team, one repository and one scan |

Only the last path runs all services together. The root `cli` subcommand talks to a running integrated stack. It does not start the stack.

## Prepare a workstation

1. Install Git, Bash, curl, OpenSSL, Podman and a Compose provider. On macOS or Windows initialize a Podman machine once with `podman machine init` if one does not exist, then `podman machine start`. On Windows run the scripts from WSL with access to Podman. Linux can use native rootless Podman.
2. Check `podman info` and `podman compose version`. Allow registry access for cold builds. Keep loopback ports 5432, 8080, 8443 and 8444 available. Use a current browser with TLS 1.3 and X25519MLKEM768.
3. For native builds install stable Rust (the [CLI manifest](ecoscan-cli/Cargo.toml) requires at least 1.94) with Cargo, a C/C++ compiler, CMake, Make and Perl. Install Node 26 and npm for development checks. The app containers supply their own runtimes.
4. Run `./install.sh prepare` to create missing local secrets and TLS material. If needed trust only the public `.ecoscan-certs/ca/ecoscan-root-ca.crt` on the disposable device and remove that trust after use. Keep signing keys, browser traces and `.env` private. The Compose files pin database verification to `verify-full`. Do not disable certificate verification.

Check the tools for the path you chose. The root installer resolves the native scanner even for an empty startup.

```sh
git --version
cargo --version
openssl version
podman info
podman compose version
```

| Host port | Expected listener | How to check |
|---|---|---|
| 8080 | Web redirect | Use the HTTPS URL directly for the actual session. |
| 8443 | nginx | Load the dashboard and inspect the mock badge or live sign-in form. |
| 8444 | Rust API | Open [liveness](https://localhost:8444/healthz), then [readiness](https://localhost:8444/readyz). Only the second checks the database. |
| 5432 | PostgreSQL | Check the database container's health and migration output. The browser never connects here. |

## Individual services

Run one block at a time. Leave the process running while inspecting it and use the last command to stop it.

### Native CLI without a server

```bash
(cd ecoscan-cli && cargo build --release --locked)
ecoscan-cli/target/release/ecoscan rules verify
ecoscan-cli/target/release/ecoscan scan dashboard/src --no-history --metadata-preview --redact-paths --redact-git
```

This builds for the current machine only. Review the [CLI reference](ecoscan-cli/README.md) before sending metadata. A local scan does not need a cloud account.

### PostgreSQL and Liquibase

```bash
./ecoscan-liquibase/install.sh up
./ecoscan-liquibase/install.sh logs
./ecoscan-liquibase/install.sh down
```

The migration container should exit successfully after applying the [master changelog](ecoscan-liquibase/db/changelog/db.changelog-master.yaml). PostgreSQL remains available until shutdown.

### API with its own database

```bash
./ecoscan-api/install.sh up
./ecoscan-api/install.sh logs
./ecoscan-api/install.sh down
```

This profile starts its own PostgreSQL and Liquibase. Keep the sibling folders together. Open [readiness](https://localhost:8444/readyz) and [OpenAPI](https://localhost:8444/api/v1/openapi.yaml) before shutdown. The database starts empty.

### Dashboard with sample data

```bash
VITE_MOCK_PROFILE=demo ./dashboard/install.sh up
./dashboard/install.sh logs
./dashboard/install.sh down
```

Open [the dashboard](https://localhost:8443). The demo has 25 teams and 50 repositories. Other [mock profiles](dashboard/MOCK_DATA.md) exercise empty and large directories. This profile does not require the API.

## Integrated stack

Choose **one** starting command.

| Command | Outcome |
|---|---|
| `./install.sh up` | Fresh database, migrations, API and dashboard in API mode |
| `./install.sh e2e` | Same reset and startup, then a native upload of the bundled fixture and database count checks |

1. Check `./install.sh status` and inspect `./install.sh logs liquibase` and `./install.sh logs api`. The migration job finishing is normal.
2. Open [the UI](https://localhost:8443) and register the first local account in `acme` before running live tests. It becomes the local administrator. Later users default to developer. The empty installation should show no sample data.
3. Run `./install.sh cli ./ecoscan-cli/tests/fixtures --requests 500000` to add a scan without restarting the stack. The wrapper supplies test credentials and example modeling assumptions. Check the repository and scan history in the UI. Summary aggregation is asynchronous.
4. To exercise the full suites later, use the following sequence with the integrated stack running. The live suite creates data. The installer smoke flow alone does not cover these tests.

```bash
bash tests/check.sh
EXAMPLES=20 bash tests/live.sh
```

The [verification guide](tests/README.md) lists Rust HTTP, OpenAPI, Pact, Schemathesis, Playwright and load commands. Run load exercises only against a dedicated disposable installation.

5. Run `./install.sh down` to stop. Use `./install.sh down -v` for immediate volume removal. The next start always resets data.

## Read the smoke test like a trace

```sh
./install.sh logs e2e
./install.sh logs cli
./install.sh logs api
```

- **Before the upload**, the installer checks that PostgreSQL SSL is on and the team and repository counts are `0,0`. An error here precedes the scanner. Check setup, database and Liquibase logs in that order.
- **During the upload**, the [wrapper](install.sh) chooses `gcp-europe-west2`, defaults to `Platform Engineering` and requires server acknowledgement. It disables local history. The server still keeps the receipt.
- **After the upload**, expect `1,1,1` for teams, repositories and scans. The bundled fixture normally has `component:ecoscan-cli/tests/fixtures` scope in this Git checkout. An unscanned default branch is therefore possible. The smoke check counts persisted rows. It does not assert promotion or a passing quality gate.

To see a promoted scan locally, use a complete checkout you are authorized to analyze. Inspect a preview first. Run the second command only when the preview identifies the intended repository and the current branch is its default. Substitute the actual branch name for `main`. A previous registration already determines the default for an existing repository.

```sh
ecoscan-cli/target/release/ecoscan scan . --metadata-preview
ECOSCAN_DEFAULT_BRANCH=main ./install.sh cli . --requests 500000
```

Select the new receipt in **Scans → history**. Look for **Promoted**, then check the repository and finally Overview. If **History only** appears, use the [promotion walkthrough](ARCHITECTURE.md#which-scan-changes-the-score). Two scans on one UTC day do not create two trend dates.

## Recovery

| Symptom | Action |
|---|---|
| Port or container already in use | Inspect `podman ps -a` and stop the previous profile with its own installer. |
| Browser rejects TLS | Check the active CA, host clock and hybrid support. Use the localhost URLs above. |
| API unavailable | Inspect the database and migration logs first, then API logs. Check `./install.sh logs setup` for build failures. |
| No results | Confirm the organization and API mode. Check `./install.sh logs cli`, ingestion status and the selected time range. |
| A test needs a clean tenant | Start again only after saving any needed local evidence outside Git. |

Never use a local installer as a cloud migration or deployment command.
