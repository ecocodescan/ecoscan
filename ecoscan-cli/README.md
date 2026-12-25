# Ecoscan CLI

The Rust scanner analyzes a working tree, a Git selection or staged files. It can report findings locally, estimate annual resource use and publish scan metadata to Ecoscan. Build from the checked-out source when a matching release is unavailable.

![Discover files, analyze code and evaluate policy locally. Preview the envelope before a separate publication.](../docs/images/scanner.svg)

[Installation](#installation) · [Docker](#docker) · [Per-rule benchmark ranges](benchmarks/README.md) · [Research and measurement protocol](METHODOLOGY.md) · [Measure a deployment](MEASUREMENT.md) · [Compare workloads and idle energy](WORKLOAD.md) · [Sustainability gap analysis](SUSTAINABILITY.md) · [Review a repository](#review-a-repository) · [Rules](RULEBOOK.md) · [Architecture](ARCHITECTURE.md) · [Local API](../LOCAL_SETUP.md)

## First scan from source

Run from `ecoscan-cli/` in a Git checkout. You need Cargo, a C/C++ toolchain, CMake, Make and Perl. No account or database is needed for this exercise.

```sh
cargo build --release --locked
target/release/ecoscan rules verify
target/release/ecoscan scan tests/fixtures --rule ES-PY-21 \
  --metadata-preview --redact-paths --redact-git
```

Open [analytics.py](tests/fixtures/analytics.py) and locate `export_orders`. It counts paid orders by loading a fresh query result. Find the matching entry in `findings`. The redacted file label is stable enough to correlate observations. The suggested fix is still readable. To inspect actual paths in a private terminal, repeat the preview without `--redact-paths`.

The current `0.0.1` registry includes **334 entries across 307 distinct IDs**, spanning 23 language and infrastructure targets. The [rulebook](RULEBOOK.md) describes seven external reference families and original checks. Use the [custom rules template](rules/custom-rules.example.toml) for project-specific patterns.

The [original allocation checks](RULEBOOK.md#original-allocation-checks) flag redundant list construction around Python ranges and temporary vector copies in Rust. Use `ecoscan rules --source custom` to inspect the built-in review hints. Validate the suggested change against the actual workload before claiming energy savings.

[Review a repository](#review-a-repository) · [Configure policy](#coverage-and-policy) · [Recover a delivery](#metadata-delivery-and-recovery) · [Calculate SCI](#interpreting-measurements)

## Table of Contents

1. [Installation (`install.sh`)](#installation)
2. [CLI Commands & Flags](#cli-commands--flags)
3. [Terminal Output Format (`ecoCode`) & HTML Reports](#terminal-output-format--html-reports)
4. [Supported Languages & Frameworks](#supported-languages--frameworks)
5. [Custom Rules & Ignores](#custom-rules--ignores)
6. [Architecture & Computation Formulas (`ARCHITECTURE.md`)](#architecture--engineering-standards)
7. [Methodology references](#methodology-references)

---

## Installation

### Docker

From the **repository root**, build the standalone CLI and scan the fixtures without network access or writes to the source tree.

```sh
docker build -t localhost/ecoscan-cli:local ecoscan-cli
docker run --rm --network none localhost/ecoscan-cli:local rules verify
docker run --rm --network none --read-only \
  -v "$PWD/ecoscan-cli/tests/fixtures:/workspace:ro" \
  localhost/ecoscan-cli:local scan . --no-history --profile aws-us-east-1 -f json
```

Replace the fixture directory with the absolute path to your repository. The image runs as UID/GID 10001 in `/workspace`. It includes Git, CA certificates and GNU time. Pass CLI arguments directly after the image tag. Podman accepts the same commands with `podman` in place of `docker`.

- For Git selections, mount the whole checkout including `.git`. If Git rejects different ownership, run with `--user "$(id -u):$(id -g)"` and `--no-history` on Linux.
- For persistent SQLite history, omit `--read-only` and `--no-history` and add `-v ecoscan-home:/home/ecoscan` before the image name. Use a separate volume for each project mounted at the same path.
- For a saved image, run `docker load -i ecoscan-cli/dist/ecoscan-cli-linux-arm64.docker.tar.gz` in place of the build step on ARM64. Build from source above for other architectures. Rebuild the image to upgrade.

### Install a published binary or build from source

`install.sh` supports **macOS (Apple Silicon / Intel)**, **Linux** (`x86_64` musl / `aarch64`), and **Windows (WSL2 / Git Bash)**. When published release artifacts exist on GitHub Releases (built via `../.github/workflows/cli-release.yml`), `install.sh` downloads the machine-native executable directly with SHA-256 verification and installs it to `~/.local/bin/ecoscan` **without waiting for Rust or Cargo to be installed**. Only if no release tarball matches (e.g., building unreleased source or `--build-from-source`) does it fall back to Cargo/rustup.

From the repository root, use `bash ecoscan-cli/install.sh`. From `ecoscan-cli/`, use `./install.sh`. The installer at the workspace root manages the disposable application stack. The [release workflow](../.github/workflows/cli-release.yml) builds native packages from matching version tags.

Use these options from `ecoscan-cli/`. Each line is a separate example.

```bash
./install.sh --prefix /usr/local/bin     # Custom installation directory
./install.sh --build-from-source         # Force compilation from source via Cargo
./install.sh --from-source .             # Build from an explicit source path
./install.sh --yes                       # Non-interactive prerequisite install
./install.sh --uninstall                 # Remove installed ecoscan binary
./install.sh --version                   # Show target installer version
```

To install the current checkout with Cargo, run this from `ecoscan-cli/`.

```bash
cargo install --path . --locked
```

---

### Native publishing and metadata review

The CLI compiles to an operating-system executable. Release targets are Apple Silicon and Intel macOS, Linux x86_64 musl, Linux ARM64 GNU and Windows x86_64. Use `./install.sh --binary-only --yes` to prohibit toolchain fallback. Configure `ECOSCAN_REPO_SLUG` or `ECOSCAN_RELEASE_URL` for your release host. Publishing a matching release and a SHA-256 sidecar is required for remote installs. A checksum protects integrity, and trusted distribution still requires authenticated release provenance.

```sh
cargo build --release --locked
target/release/ecoscan scan tests/fixtures --no-history --carbon \
  --profile gcp-europe-west2 --requests 500000 --metadata-out /tmp/scan.json
# Supply ECOSCAN_INGEST_API_KEY from your secret manager before publishing.
target/release/ecoscan scan . --carbon --profile gcp-europe-west2 --requests 500000 \
  --org acme --team Platform --service payments --api-strict \
  --api-url https://localhost:8444 --api-ca-cert ../.ecoscan-certs/ca/ecoscan-root-ca.crt
```

`--requests` is the monthly modeled request count. Use a positive workload, site-specific electricity intensity and suitable hardware assumptions. Select the profile explicitly for comparisons. `--metadata-out` exports the upload envelope with the same scan UUID. Retain that file only where authorized. Replaying the same metadata preserves idempotency. Starting another scan generates a new ID. The API upload sends metadata over TLS 1.3 with X25519MLKEM768. Release upgrades use a verified HTTPS client. Anonymous HTTP is limited to local test collectors and the optional local history viewer.

The CLI does not transmit the source tree. File names, rule descriptions, suggested fixes and Git references may still reveal sensitive context. Review the JSON and scan exclusions before enabling uploads. The [architecture guide](ARCHITECTURE.md) explains calculation assumptions.

## Review a repository

Build from the CLI directory with `cargo build --release --locked`. Source builds require a C/C++ toolchain for the native grammars and bundled libraries. The installed executable carries the parsers. Git is required for index and diff scans.

```sh
target/release/ecoscan doctor .
target/release/ecoscan rules verify
target/release/ecoscan rules coverage
target/release/ecoscan rules explain ES-VUE-04
target/release/ecoscan scan ../dashboard/src --coverage --min-coverage 90 --no-history
target/release/ecoscan plan ../dashboard/src
```

Use `scan . --metadata-preview` to review the API body without network exports or a new history record, including when an API URL is set in the environment. Ordinary scans can publish automatically through environment settings. `doctor` reports configured credential presence and local checks. `doctor --online` also calls the configured HTTPS health route without sending application credentials.

### Five built-in advisory checks

Default scans include these checks. They use the `custom` source and `in-progress` status, so `--status approved` excludes them. The [rulebook](RULEBOOK.md#public-guidance-and-detector-limits) explains the public sources, detection limits and what to measure before claiming energy savings.

| ID | Language | What to review |
|---|---|---|
| `ES-HTML-01` | HTML | A font preload without `crossorigin` may cause a duplicate download. |
| `ES-JS-06` | JavaScript, TypeScript | An explicit `window.XMLHttpRequest` followed by synchronous `open()` can block the main thread. |
| `ES-PY-21` | Python | `len()` on a fresh Django QuerySet can retrieve every row just to get the count. |
| `ES-PY-22` | Python | A truth test on a fresh Django QuerySet can retrieve every row just to check for matches. |
| `ES-PY-23` | Python | Explicitly disabling Parquet compression may increase storage and transfer volume. Compare CPU costs too. |

To try the five checks on the bundled examples, run these commands from `ecoscan-cli` after building the release binary. The filtered scan should report one finding per ID.

```sh
target/release/ecoscan rules explain ES-PY-21
target/release/ecoscan scan tests/fixtures --no-history --rule ES-HTML-01,ES-JS-06,ES-PY-21,ES-PY-22,ES-PY-23
```

### Decide what to scan

| Invocation from the Git root | Input | Effect on the shared dashboard |
|---|---|---|
| `ecoscan scan . --staged` | Staged blobs, including edits that differ from the working tree | Local feedback only |
| `ecoscan scan . --since main --affected` | Changed components and their dependents | Local feedback only |
| `ecoscan scan dashboard --metadata-preview` | Whole subdirectory | Preview only. Publishing that scope would create component history. |
| `ecoscan scan . --rule ES-PY-21 --metadata-preview` | One detector at the repository root | Preview only. A regular filtered submission cannot replace repository facts. |
| `ecoscan scan . --metadata-preview` | Whole working tree | Inspect the declared scope and digest before authorizing a separate publish. |

A full traversal and a repository-wide scan are different concepts. Traversing every file in one package is complete for that package. It provides no evidence about sibling packages. Check [how promotion works](../ARCHITECTURE.md#which-scan-changes-the-score) before planning a CI rollout.

### Coverage and policy

The JSON `coverage` object includes the scope, discovered paths, unsupported types, unreadable paths, binary or invalid UTF-8 files, files over 4 MiB and analyzed percentage. `--coverage` adds a summary on stderr. Coverage uses the discovered files in scope after ignore and exclusion rules. Explicit language filters remove other recognized languages. Unrecognized files remain in the denominator. A counted file can contain constructs outside the detector set. An empty scan returns `Not analyzed` with score placeholder 0, no SCI model and no repository upload. Set `--min-coverage` to reject empty input. A failed gate exits 1. Execution errors exit 2.

`--policy-pack` accepts `frontend` (Vue, JavaScript, TypeScript, HTML, CSS), `backend` (service languages and SQL), `ai` (Python) or `enterprise` (default minimum score 85 and zero critical findings). `--profile` remains the deployment profile for carbon modeling. CLI thresholds override configured defaults. The following optional sections belong in `.ecoscan.toml`.

```toml
[policy]
version = "1.0"
pack = "enterprise"
minimum_score = 85
minimum_coverage = 90
maximum_critical = 0
maximum_major = 5

[rules]
approved = true
experimental = true
require_suppression_reason = true
suppression_expiry_days = 90

[components."packages/data"]
owner = "Data"
minimum_score = 80

[components."apps/web"]
owner = "Experience"
depends_on = ["packages/data"]
```

Set `experimental = false` to omit in-progress and open-PR checks. The maturity switches replace the top-level status list when specified. For a temporary exception, place a language comment such as `// ecoscan-ignore ES-RS-05 -- isolated client for tenant expires=YYYY-MM-DD` beside or above the finding. Replace the date with an actual UTC date within the allowed window. Expired or incomplete exceptions leave the finding active. New checks are review hints. They can affect scores and gates under the default status filter.

`scan . --staged` reads index blobs. `scan . --changed --affected` and `scan . --since main --affected` expand scope to changed components and their transitive dependents in the working tree. Cargo and npm dependencies can be inferred from uniquely named local packages. Add explicit `depends_on` paths for other systems, aliases or ambiguous names. Changes outside a component select the entire workspace. Full scans record scores with the previous local score in JSON. A file belongs to its deepest component. Git-scoped runs skip repository history and publication. Use a nonempty full scan for metadata export.

### Metadata delivery and recovery

![Direct submissions return receipts. Queued submissions return a job ID before storage and rollup complete.](../docs/images/delivery.svg)

| Need | Choose | Confirm |
|---|---|---|
| Require the API to commit before CI succeeds | Synchronous upload with `--api-strict` | Successful acknowledgement. A local gate can independently fail the run. |
| Keep a failed delivery on a persistent runner | Add `--queue-on-failure` and a private `--queue-dir` | Review pending items and replay to the original endpoint with fresh credentials. |
| Let the server process the scan later | Use `--async-upload` with a persisted publisher | Check the job in **Scans → jobs**. Acceptance alone does not establish promotion. |

The following sequence shows synchronous delivery with local recovery. The publish line transmits metadata. Set the destination, credential and authoritative branch in the intended environment before running it.

```sh
ecoscan scan . --metadata-preview --redact-paths --redact-git
# Configure ECOSCAN_API_URL, ECOSCAN_API_CA_CERT and ECOSCAN_API_TOKEN securely.
ecoscan scan . --publish --queue-on-failure --api-strict --redact-paths --redact-git
ecoscan publish pending
ecoscan publish retry
```

Preview and delivery are separate invocations with different scan IDs. `--metadata-out` on a publishing run captures the same envelope. API findings omit snippets and absolute paths. Optional path labels use a truncated SHA-256 hash and are linkable. Git redaction drops the commit and substitutes the branch. Organization, repository, team and rule descriptions remain visible. These flags apply to ingestion metadata. Treat local reports, history, custom rule text and separate OTLP exports as sensitive.

Delivery attempts use the original scan ID and bytes. A permanent HTTP error such as 403 stops immediately. Transient failures can enter an opt-in SQLite queue. `--api-strict` still fails CI when a scan is queued. Retry uses credentials supplied at retry time and the same endpoint. Use `--queue-dir` consistently for a custom location. The default directory is `delivery` beside the default history database. Store it on a private encrypted volume. The queue contains plaintext metadata, no credential headers, up to 100 pending payloads or 64 MiB of payload bytes. Opening it removes items older than seven days. New payloads preserve observedAt across retries. Legacy queued requests without a timestamp use the receipt time. A failed replay stops at the first undelivered item.

### Interpreting measurements

[Confidence and electricity reporting](CONFIDENCE.md) describes measured best and worst savings, paired 95% intervals, meter error and held-out prediction accuracy.

For [language comparisons, CPU and RAM counters, idle time and scale-down](WORKLOAD.md), use one time-aligned inventory per deployment run. The following commands inspect local evidence.

```sh
ecoscan capacity ../deploy/kubernetes/api.yaml ../deploy/kubernetes/dashboard.yaml ../deploy/kubernetes/scaling.yaml ../compose.yaml
ecoscan measure --operations --save period.json
ecoscan measure --input examples/quiet.json
ecoscan workload
```

For a time-varying deployment, use the [measurement guide](MEASUREMENT.md). Run these examples from the CLI directory. The included JSON uses synthetic solar and grid factors.

```sh
target/release/ecoscan measure --input examples/solar-grid.json
target/release/ecoscan measure --save deployment.json
target/release/ecoscan scan . --measurement deployment.json --no-history -f json
```

A plain scan omits carbon unless a deployment profile is configured. Without a profile, `scan --carbon` prompts for a time window, physical electricity sources, workload and component energy. Supply a saved inventory for CI. The inventory contains operational metadata. Protect it and any SQLite history that stores it.

Explicit annual profiles use illustrative assumptions. Check the resolved profile, grid source, workload and boundary. Unknown profiles including `azure-uk` are rejected. Finding-based savings are hypothetical. Eco-Score uses static findings and estimated remediation effort. See the [gap analysis](SUSTAINABILITY.md) for limits.

`plan` groups findings by rule and language and sorts by severity, effort and count. Supply `--evidence FILE` for detection precision. Benchmark a representative workload before and after a change. `bench` JSON includes the Git commit when available. Timing and estimated power have different sources.

For externally supplied quantities in one window, use the separate `sci` command. This example allocates 1,000 g of embodied emissions to 5,000 units of 1,000 requests. The result is 1 g CO₂e per 1,000 requests. The optional ±1 kWh energy uncertainty produces a range of 0.96 to 1.04 g CO₂e per 1,000 requests. It leaves intensity and embodied allocation fixed.

```sh
ecoscan sci --energy-kwh 20 --grid-g-kwh 200 --embodied-g 1000 \
  --units 5000 --unit "1000 requests" --boundary "service and database" \
  --energy-source "meter A" --grid-source "site average" \
  --observed-at 2026-12-01T00:00:00Z --energy-error-kwh 1
```

See the [rule inventory](RULEBOOK.md) and [architecture](ARCHITECTURE.md) for implementation limits.

## CLI Commands & Flags

| Command / Flag | Behavior |
|---|---|
| `ecoscan` | Displays what Ecoscan is, what frameworks it enforces, and usage examples |
| `ecoscan -v` / `ecoscan --version` | Shows tool and `ecoCode` rules engine version (`ecoscan 0.0.1 (ecoCode rules engine v0.0.1)`) |
| `ecoscan -h` / `ecoscan --help` | Prints full CLI help and flag documentation |
| `ecoscan doctor [--online]` | Check local configuration and optionally probe the API |
| `ecoscan rules verify` / `rules coverage` / `rules explain ID` | Check detector examples, list coverage gaps and inspect advice |
| `ecoscan evidence --input FILE` | Evaluate labeled detections and held-out meter predictions |
| `ecoscan plan <path> [--evidence FILE]` | Group findings into a JSON remediation plan |
| `ecoscan sci --help` | Show required parameters for SCI calculations from external measurements |
| `ecoscan scan --coverage --min-coverage N` | Show skipped-file counts and enforce an analysis threshold |
| `ecoscan scan --changed --affected` | Include changed components and their dependents |
| `ecoscan scan --metadata-preview` | Print the ingestion envelope and disable publishing |
| `ecoscan publish pending` / `publish retry` | Inspect queued IDs or replay pending metadata |
| `ecoscan scan` | Recursively scans the current directory (`.`) and all subdirectories |
| `ecoscan scan <path>` | Scans a specific folder or single source file |
| `ecoscan scan --staged` / `--changed` / `--since <REF>` | Git-diff scanning for staged changes, dirty working tree, or PR commits since `<REF>` |
| `ecoscan scan --watch [--interval-ms N]` | Continuously watches files for changes and re-scans live with `ProjectProfile`, carbon impact, Eco-Score/issue/energy-waste deltas, & `--top` |
| `ecoscan scan --top N` | Limit displayed findings table rows to top `N` highest-severity findings (auto-expands columns when `COLUMNS >= 180`) |
| `ecoscan scan --no-cache` | Bypass incremental SHA-256 content-addressed file scan cache and re-analyze all files from scratch |
| `ecoscan scan --otlp [URL]` | Push OpenTelemetry OTLP/HTTP JSON sustainability metrics (`--otlp-header K=V`, `--otlp-strict`, `OTEL_EXPORTER_OTLP_*`) |
| `ecoscan serve` | Launch built-in local HTTP/1.1 Team Sustainability Web Dashboard (`--host 127.0.0.1 --port 8787`, `/`, `/api/dashboard`, `/api/health`) |
| `ecoscan -i <pattern>` / `--ignore <pattern>` | Ignores findings by **rule ID**, **rule name substring**, **file name**, or **folder name** (repeatable or comma-separated) |
| `ecoscan -r <arg>` / `--rule <arg>` | Filters by built-in **rule ID**, loads custom rules from a **`.toml`/`.json` file**, or defines an **inline custom rule** |
| `ecoscan --html [FILE]` | Generates a standalone interactive HTML5 report with **inline SVG SQLite trend charts**, **Project Topology**, and **Quality Gate** status |
| `ecoscan scan -f <format>` | Output format: `terminal` (default table), `detailed`, `compact`, `json`, `sarif`, `markdown` (PR bot summary), `html` |
| `ecoscan scan --source <fw>` | Filter by framework: `creedengo`, `cast`, `gsf`, `rgesn`, `gwf`, `gmt`, `aws-sus`, `custom`, `all` |
| `ecoscan scan -l <langs>` | Filter target languages (e.g. `java,python,ts,dart,go,cpp,ruby,terraform,sql,dockerfile`) |
| `ecoscan scan -s <status>` | Filter maturity status: `approved`, `in-progress`, `open-pr`, `all` |
| `ecoscan scan --severity <sev>` | Minimum severity threshold: `info` (`low`), `minor` (`medium`), `major` (`high`), `critical` |
| `ecoscan scan --max-critical N` / `--max-high N` / `--max-medium N` / `--max-low N` | Enterprise Quality Gate caps by severity (`CRITICAL`, `HIGH (Major)`, `MEDIUM (Minor)`, `LOW (Info)`) — exits `1` if exceeded |
| `ecoscan scan --max-per-rule N` / `--max-rule ID=N` | Fail if any rule (or named rule) exceeds `N` findings |
| `ecoscan scan --min-score F` / `--max-sci F` / `--fail-on-regression` | Sustainability SLO gates (`Eco-Score >= F`, `SCI <= F gCO2eq/1k req`, no regression vs history/`--baseline`; partial `--changed`/`--staged`/`--since` gates fail on newly introduced findings even with `--no-history`) |
| `ecoscan scan --save-baseline <FILE>` / `--baseline <FILE>` | Save or diff against a portable baseline fingerprint snapshot JSON |
| `ecoscan scan --org O --team T --service S --env E` | Attach multi-tenant company/team/service/environment attribution saved to SQLite |
| `ecoscan fix [--dry-run] [<path>]` | Deterministically auto-remediate supported rules (supports `--staged`, `--changed`, `--since`) |
| `ecoscan suppress <file> -l N -r ID [--reason R]` | Insert language-appropriate inline `ecoscan-ignore` comment (idempotent, `--dry-run`) or add ignores to `.ecoscan.toml` via `--config` |
| `ecoscan lsp` | Start IDE Language Server Protocol (JSON-RPC 2.0 over stdio) with ancestor `.ecoscan.toml` filtering, Quick Fixes & `source.fixAll.ecoscan` |
| `ecoscan audit [<path>]` | Audit manifests & lockfiles (`package-lock.json` v1/v2+, `pnpm-lock.yaml`, `yarn.lock`, `Cargo.lock`, `poetry.lock`, `uv.lock`, `go.mod`, `go.sum`, `pubspec.yaml`, `pubspec.lock`), duplicate deps, & SWDM v4 bundle CO2 (`--max-bundle-kb`, `--max-dupes`) |
| `ecoscan correlate --source S --file F` | Ingest Kepler/Scaphandre/PowerJoular Prometheus metrics or CodeCarbon `emissions.csv` into SQLite & summarize observations (`--calibrate`) |
| `ecoscan bench --profile NAME [-n N] [--compare-last] -- <CMD>` | Benchmark wall latency, CPU %, peak RSS, DVFS energy (`mWh`/`J`), & `mgCO2eq` of any command and persist/compare runs in SQLite |
| `ecoscan compare FROM TO` | Side-by-side what-if comparison across cloud regions, VM SKUs (`--from-instance`/`--to-instance`), grids, and descriptive language benchmarks (`--from-lang`/`--to-lang`) |
| `ecoscan upgrade [--check] [--archive PATH]` | Self-upgrade from GitHub Releases or verified offline `.tar.gz`/binary + `.sha256` with atomic replacement |
| `ecoscan completions <shell>` | Generate shell tab-completions for `bash`, `zsh`, `fish`, `powershell`, `elvish` (also auto-installed by `install.sh` when supported) |
| `ecoscan export [--org O] [--team T] [-f json\|otlp] [--otlp URL] [--out FILE]` | Export company/team sustainability metrics as dashboard JSON or OpenTelemetry OTLP/HTTP payload (and optionally push directly) |
| `ecoscan rules` | Lists all 334 catalog entries (supports `-l`, `-s`, `--source`, `-t`, `-f json`) |
| `ecoscan explain <RULE_ID>` | Prints full environmental impact, remediation cost, and reference link |
| `ecoscan languages` | Shows all 23 supported languages, file extensions, and per-status rule counts |
| `ecoscan init` | Creates a starter `.ecoscan.toml` config (including `[carbon]`, `[organization]`, and `[quality_gate]`) |
| `ecoscan history` | Lists past scans recorded in SQLite (supports `--show <id>`, `--project`, `--org`, `--team`, `--clear` / `--clear-history`, `--prune`, `--older-than-days`, `--keep`, `--clear-cache`, `--html`, `-f json`) |
| `ecoscan cache stats \| prune \| clear` | Inspect incremental SHA-256 cache entries/disk footprint, prune deleted/expired cache rows, or clear cache per project/globally |
| `ecoscan stats` | Shows longitudinal Eco-Score sparklines, resolution velocity, top rules, and hotspot files from SQLite |
| `ecoscan diff [<idA> <idB>]` | Compares two scans (or the latest two scans) showing Eco-Score delta, newly introduced, and resolved issues |
| `ecoscan estimate [path] --profile NAME` | Models server/cloud energy (kWh), CO2eq, idle-vs-peak curve, DVFS scaling, ISO 21031 SCI, ARM Graviton comparison (`--instance`), carbon-aware regions, & Electricity Maps `--grid-json` |
| `ecoscan measure [--input FILE]` | Calculate interval energy and SCI from an inventory or interactive answers |
| `ecoscan scan --measurement FILE` | Include a window report and evaluate an optional request SCI gate |
| `ecoscan scan --carbon` | Ask for an inventory or expand a configured annual scenario |
| `--db <PATH>` / `ECOSCAN_DB` | Override SQLite history database path (defaults to `~/.ecoscan/history.db`) |
| `--no-history` | Run `ecoscan scan` without recording to SQLite |

---

## Terminal Output Format & HTML Reports

### Terminal Console Dashboard (`ecoCode v0.0.1`)

When running `ecoscan scan` or `ecoscan scan <path>`, Ecoscan renders a modern multi-panel sustainability console featuring:
1. **Header & Project Info Panel** (`ecoCode v0.0.1` / `Ecoscan v0.0.1`, project name, repository & git revision, team/org/service attribution, repository topology, scanned files/LoC, languages, build systems, and frameworks)
2. **Eco-Score Spotlight, Footprint KPIs & Methodology Panel** (`0–100` visual Eco-Score gauge & Grade `A+`–`F`, Total Energy `kWh/yr`, Energy Waste `kWh/yr` & `-%`, CO2 emissions & savable `kgCO2eq/yr`, ISO/IEC 21031 SCI, live mathematical breakdown of `0.70 * S_density + 0.30 * S_debt` & 4 domain pillars)
3. **Findings Table** (`Severity`, `Rule ID`, `Rule Name`, `Issue Type`, `Issues`, `Suggested Fix`, `File Name`, `Row`, `Col`)
4. **Severity Distributions & Breakdown** (progress bars, percentage share, penalty weight, effort per severity, top rules & hotspot files)
5. **Comparison vs Previous Scan** (previous scan date/commit, Eco-Score delta, net/new/fixed issues, energy consumed & energy waste deltas persisted in SQLite)
6. **Developer Guidance & Next Steps** (tailored celebration banner for spotless `100.0/100` runs or prioritized triage/auto-fix actions when waste is found)

```text
╭─ Ecoscan Sustainability Analyzer ──────────────────────────── ecoCode v0.0.1 · Ecoscan v0.0.1 ─╮
│ Project  : my-service                            Repo     : acme/my-service                    │
│ Team     : green-platform (Org: acme)            Git Rev  : main @ a1b2c3d4                    │
╰────────────────────────────────────────────────────────────────────────────────────────────────╯
╭──────────┬────────────────┬──────────────────────┬─────────────────┬──────────────────────────╮
│ Severity │ Rule ID        │ Rule Name            │ Issue Type      │ Issues                   │ ...
├──────────┼────────────────┼──────────────────────┼─────────────────┼──────────────────────────┤
│ HIGH     │ CAST-06        │ SQL: Avoid SELECT/.. │ SQL · CAST      │ Missing WHERE [10min]    │ ...
╰──────────┴────────────────┴──────────────────────┴─────────────────┴──────────────────────────╯
```

Switch views anytime:
- `--format detailed` — source-line caret excerpts with impact & metadata
- `--format compact` — `file:line:col` single-line output for editors/CI
- `--format json` / `--format sarif` — structured CI/CD and GitHub Code Scanning output
- `--html report.html` — rich self-contained HTML5 report with light/dark theme (`prefers-color-scheme`), Eco-Health score, KPI cards, live search, and filters by severity, framework, and language

---

## Supported Languages & Frameworks

| Language / Target | Extensions / Files |
|---|---|
| Java | `.java` |
| Python | `.py`, `.pyw` |
| JavaScript | `.js`, `.jsx`, `.mjs`, `.cjs`, `package.json` |
| Vue | `.vue` including template, script, setup and style blocks |
| TypeScript | `.ts`, `.tsx`, `.mts`, `.cts` |
| PHP | `.php`, `.phtml` |
| C# | `.cs` |
| Go | `.go` |
| C | `.c`, `.h` |
| C++ | `.cpp`, `.cc`, `.cxx`, `.hpp`, `.hxx` |
| Ruby | `.rb`, `.rake`, `Gemfile`, `Rakefile` |
| HTML | `.html`, `.htm` |
| CSS / SCSS | `.css`, `.scss` |
| Swift | `.swift` |
| XML / Android / SVG | `.xml`, `.svg` |
| Kotlin | `.kt`, `.kts` |
| Kubernetes / CI / Helm YAML | `.yaml`, `.yml` (`.github/workflows/*`, `.gitlab-ci.yml`, `values.yaml`, Compose, K8s) |
| Terraform / OpenTofu HCL | `.tf`, `.tfvars` |
| Rust | `.rs` |
| Dart / Flutter | `.dart` |
| SQL | `.sql` |
| Container build definitions | `Dockerfile`, `*.dockerfile`, `Dockerfile.<env>`, `Containerfile`, `*.Containerfile`, `Containerfile.<env>` |
| Shell | `.sh`, `.bash`, `.zsh` |

---

## Custom Rules & Ignores

### Ignore by Rule ID, Rule Name, File Name, or Folder (`-i` / `--ignore`)

```bash
# Ignore a specific rule ID and a rule name phrase
ecoscan scan . -i GCI74 -i "select distinct"

# Ignore specific file names or folders
ecoscan scan . -i legacy_migrations -i generated.sql

# Combine ignores comma-separated
ecoscan scan . -i GCI74,Dockerfile,vendor_scripts
```

### Custom Rules (`-r` / `--rule` or `.ecoscan.toml`)

1. **External TOML / JSON rule file:**
   ```bash
   ecoscan scan . -r rules/custom-rules.example.toml
   ```
2. **Inline custom rule spec (`ID|Title|Langs|Severity|Regex|Fix`):**
   ```bash
   ecoscan scan . -r "NO-BUSY-WAIT|Avoid tight polling sleep|python,rust|major|\bsleep\s*\(0\.|Use async timer"
   ```
3. **Inline source-code suppression:**
   ```java
   // ecoscan-ignore CAST-06
   String sql = "SELECT id FROM lookup_values";
   ```

---

## Architecture & Engineering Standards

See **[`ARCHITECTURE.md`](ARCHITECTURE.md)** for full system diagrams, lexer/engine design, the Ecoscan scoring formula, DVFS CMOS power, CCF/Boavizta embodied emissions, SWDM v4, ISO/IEC 21031 SCI, language labels, Quality Gate & SLO evaluation, LSP & Auto-Fix pipelines, Project Topology detection, and the SQLite and telemetry schema.

Built following Google Rust and standard Rust community idioms (`rustfmt` formatted, `clippy --all-targets -D warnings` clean):

- `src/model.rs` — Domain types (`Language`, `RuleSource`, `IssueCategory`, `Severity` + enterprise labels, `OrgMetadata`, `RepoTopology`, `ProjectProfile`, `QualityGatePolicy`, `evaluate_quality_gate`) + unit tests
- `src/project.rs` — Multi-language, multi-build-system (`Cargo`, `npm`/`pnpm`/`yarn`/`bun`, `Maven`, `Gradle`, `Poetry`/`uv`/`pip`, `Go`, `Composer`, `.NET`, `Flutter`/`Pub`, `Docker`, `Compose`, `Helm`, `Terraform`), framework, and Monorepo vs Single Repo classifier + unit tests
- `src/audit.rs` — Multi-ecosystem SBOM manifest/lockfile auditor (`package.json`, `package-lock.json` v1/v2+, `pnpm-lock.yaml`, `yarn.lock`, `Cargo.toml`, `Cargo.lock`, `requirements.txt`, `poetry.lock`, `uv.lock`, `go.mod`, `go.sum`, `pubspec.yaml`, `pubspec.lock`), duplicate dependency finder, and SWDM v4 JS bundle CO2 estimator
- `src/carbon.rs` — Energy, server idle-vs-active power curve, DVFS CMOS scaling, CCF RAM & PUE, Boavizta embodied amortization, 20 Cloud VM SKUs (`--instance`) + ARM64 Graviton migration comparison, carbon-aware region table (with region presets), side-by-side scenario modeling (`ecoscan compare`), Electricity Maps JSON loader (`--grid-json`), SWDM v4 egress, ISO/IEC 21031 SCI, language labels, and optimization savings + unit tests
- `src/config.rs` — `.ecoscan.toml` ancestor-walking loader (`[carbon]`, `[organization]`, `[quality_gate]`), custom rule compiler, glob/token `IgnoreMatcher`, `ScanFilter` + unit tests
- `src/registry.rs` — 334-entry catalog across seven reference families, custom checks and 23 languages/targets + consistency invariants tests
- `src/cache.rs` — Pure-Rust FIPS 180-4 SHA-256 digester, `ScanCacheBackend` trait, `InMemoryScanCache`, and incremental cache telemetry
- `src/engine/` — Single-responsibility modular analyzers (`common.rs` with shared `brace_depths` scope-bounded reassignment tracking, `java.rs`, `python.rs`, `javascript.rs`, `php.rs`, `csharp.rs`, `go_lang.rs`, `c_cpp.rs`, `ruby.rs`, `html_css.rs`, `swift.rs`, `xml_android.rs`, `kotlin.rs`, `dart.rs`, `kubernetes.rs`, `terraform.rs`, `rust_lang.rs`, `sql.rs`, `dockerfile.rs`, `shell.rs`, 4-hop cycle-safe `call_graph.rs`, and `dead_code.rs` for `GSF-09`/`GMT-04`/`WSG-3.9` pruning)
- `src/scanner.rs` — Parallel Rayon walker + SHA-256 incremental cache (`run_scan_with_cache`) + git diff scoping (`--staged`, `--changed`, `--since`) + baseline snapshots + two-pass call-graph & dead-code merges
- `src/fixer.rs` — Safe deterministic auto-remediation engine (`GSF-02`, `GWF-02`, `GSF-05`, `WSG-3.5`, `WSG-2.9`, `GCI36`, `RGESN-4.8`, `GMT-01`, `GCI66`, `AI-02`, `GCI89`, `AWS-SUS03-ARM`, `AWS-SUS04-LOGS`, `GCI541`) shared by `ecoscan fix` and `ecoscan lsp` + unit tests
- `src/suppress.rs` — Language-aware inline `ecoscan-ignore` insertion and root `.ecoscan.toml` `ignore = [...]` updater (`ecoscan suppress`) + unit tests
- `src/bench.rs` — Runtime command micro-benchmarker (`ecoscan bench`) measuring wall latency, `/usr/bin/time` CPU/RSS, DVFS + RAM energy (`mWh`/`J`), and `mgCO2eq` with SQLite history comparison + unit tests
- `src/upgrade.rs` — Safe binary self-upgrader (`ecoscan upgrade`) with `.sha256` verification, GitHub Releases lookup, offline `--archive` support, and atomic swap + unit tests
- `src/lsp.rs` — JSON-RPC 2.0 IDE Language Server (`publishDiagnostics`, `codeAction` Quick Fixes, & `source.fixAll.ecoscan`) honoring ancestor `.ecoscan.toml` + `ScanFilter` over stdio + unit tests
- `src/telemetry.rs` — Multi-tenant dashboard payload schema, `EnrichedScanEnvelope`, OpenTelemetry OTLP/HTTP JSON serializer & pusher (`--otlp`, `export -f otlp`), snapshot summaries (`correlate --calibrate`), `TelemetryIngestor` extension trait, and Kepler/Scaphandre Prometheus + CodeCarbon CSV parsers + unit tests
- `src/server.rs` — Built-in zero-dependency HTTP/1.1 local web dashboard server (`ecoscan serve`) exposing interactive SPA (`/`), `/api/dashboard`, and `/api/health` backed by SQLite + unit tests
- `src/storage.rs` — Versioned WAL-mode SQLite v8 persistence (`projects`, `scans` with org/team/service/env/topology/gate/energy columns, `scan_findings`, `telemetry_samples`, `file_scan_cache`, `benchmark_runs`, `cache stats/prune`, `history --clear-history --prune` + `VACUUM`, FNV-1a fingerprinting) + unit tests
- `src/output/` — Word-wrapped `ecoCode` terminal table (adaptive `COLUMNS >= 180` layout & `--top N`), Project Topology & Quality Gate printers, Markdown PR Bot reporter, HTML5 generator with Carbon/SCI cards, Eco-Score methodology, Previous-Scan comparison & inline SVG trend charts, JSON, and SARIF 2.1.0 reporters
- `action.yml`, `LICENSE` (GPL-3.0-or-later), `.pre-commit-hooks.yaml`, `.github/workflows/ci.yml`, `.github/workflows/ecoscan-pr.yml` — Turnkey GitHub Action, CI quality gates, PR bot workflow, and pre-commit hooks
- `tests/` — Integration tests, fixture suite across all ecosystems, and self-scan dogfooding gate (`self_scan_src_has_zero_issues`)

Run checks locally:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

---

## Methodology references

These references inform the catalog and models. Ecoscan also includes original checks and assumptions. Rule status describes catalog metadata. See the [evidence review](SUSTAINABILITY.md) for verified examples and limits.

1. **Creedengo / ecoCode Rules Specifications**
   - Repository: https://github.com/green-code-initiative/creedengo-rules-specifications
   - Scope: Approved rules, In-Progress rules, Open Pull Requests (`#143`, `#147`, `#154`, `#170`, `#291`, `#314`, `#324`, `#374`, `#398`, `#399`, `#402`, `#406`, `#408`, `#412`, `#446`, `#453`, `#454`, `#455`, `#456`), Android/Web/AI/IaC patterns, Flutter (`https://github.com/green-code-initiative/creedengo-flutter-mobile`, `GCI201`, `GCI202`, `GCI203-DART`, `GCI531-DART`..`GCI536-DART`), and Rust (`https://github.com/green-code-initiative/creedengo-rust`, `RS-01`..`RS-04`) (`179` rules mapped).
2. **CAST Highlight Green Impact Patterns**
   - Documentation: https://doc.casthighlight.com/greenpatterns/
   - Scope: Code-level Green IT & software sustainability patterns across Algorithmic Costs, Data Access Efficiency, Resource Economy, Avoiding Failure, and language/call-graph N+1 extensions (`CAST-01`..`CAST-12`, `GO-01`..`GO-03`, `CPP-01`..`CPP-04`, `RB-01`..`RB-04`, `CALLGRAPH-N1`).
3. **Green Metrics Tool (Green Coding Solutions)**
   - Repository: https://github.com/green-coding-solutions/green-metrics-tool
   - Scope: Deterministic container hygiene, Dockerfile base pinning & cache pruning, Compose/usage scenario healthchecks & memory limits, tight idle polling detection (`GMT-01` through `GMT-03`), orphan source module detection (`GMT-04`), and CI trigger scope hygiene (`CI-03`) (`5` rules).
4. **RGESN 2024 (*Référentiel général d'écoconception de services numériques*)**
   - Official Publication (DINUM / Arcep / ADEME, May 2024): https://ecoresponsable.numerique.gouv.fr/publications/referentiel-general-ecoconception/
   - Scope: Automatable software engineering checks from the 78 RGESN 2024 criteria — pagination vs infinite scroll (`RGESN-4.2`), web font subsets/`display=swap` (`RGESN-4.8`), input debouncing (`RGESN-4.9`), HTTP cacheability vs `no-store` (`RGESN-6.2`), retention TTLs (`RGESN-7.2` + Terraform `TF-03`), and AI model quantization (`RGESN-9.6`).
5. **Green Software Foundation (GSF) Patterns**
   - Catalog: https://patterns.greensoftware.foundation
   - Scope: Code & infrastructure Green Software Patterns covering async I/O (`GSF-01`), offscreen lazy images (`GSF-02`), GIF deprecation (`GSF-03`), DOM size (`GSF-04`), critical request deferral (`GSF-05`), cloud/Kubernetes/Helm/Terraform right-sizing & ephemeral dev environments (`GSF-06`, `HELM-01`, `TF-01`, `TF-02`, `TF-04`), CI concurrency & caching (`CI-01`, `CI-02`), AI/agent call reduction & Green AI training/LLM budgets (`GSF-07`, `AI-01`, `AI-02`, `AI-03`), unnecessary analytics tracking (`GSF-08`), and dead-code removal (`GSF-09`) (`18` rules).
6. **Green Web Foundation, W3C Web Sustainability Guidelines (WSG) & INR GR491 / CNUMR**
   - Organization: https://www.thegreenwebfoundation.org
   - W3C WSG Specification: https://www.w3.org/TR/web-sustainability-guidelines/
   - INR GR491 / CNUMR Best Practices: https://github.com/cnumr/best-practices
   - Carbon Estimation Reference (`co2.js`): https://github.com/thegreenwebfoundation/co2.js
   - Scope: System-first CSS fonts & `prefers-color-scheme` (`GWF-01`), `@import` elimination & lazy `<iframe>` (`GWF-02`), bloated legacy JS dependencies (`GWF-03`), autoplay media disabling (`WSG-2.9`), sync `document.write`/hot-loop logging (`WSG-3.2`), third-party script loading (`WSG-3.5`), unreferenced static asset pruning (`WSG-3.9`), Brotli/Gzip HTTP compression (`WSG-4.3`), and GraphQL depth/introspection limits (`GR491-API`) (`9` rules).
7. **AWS Well-Architected Framework — Sustainability Pillar & Checkov IaC**
   - Official Pillar Guide: https://docs.aws.amazon.com/wellarchitected/latest/sustainability-pillar/sustainability-pillar.html
   - Scope: `AWS-SUS02-K8S` (Kubernetes HPA/KEDA review), `AWS-SUS03-ARM` (Graviton/ARM64 Lambda & EKS node sizing), `AWS-SUS04-LOGS` (finite CloudWatch log retention / Checkov `CKV_AWS_338`), and `AWS-SUS04-NET` (S3/DynamoDB VPC Gateway Endpoints alongside NAT Gateways) (`4` rules).
8. **Sustainable Development Code (*sustainablecitycode.org*)**
   - Reference URL: https://sustainablecitycode.org
   - Scope Note: Verified online as the *Sustainable Development Code* — a municipal land-use, urban zoning, and local government sustainability ordinance framework rather than a software source-code lint catalog. Documented here for traceability; no synthetic source-code lint rules are fabricated from municipal zoning codes.
9. **Software Carbon Intensity (SCI — ISO/IEC 21031:2024) & GSF Impact Framework**
   - Specification & Framework: https://sci.greensoftware.foundation and https://if.greensoftware.foundation
   - Scope: SCI formula $\text{SCI} = ((E \times I) + M) / R$. Ecoscan uses its own CPU power curve and annual assumptions.
10. **Cloud Carbon Footprint (CCF) & Boavizta**
   - Cloud Carbon Footprint: https://www.cloudcarbonfootprint.org/docs/methodology
   - Boavizta / BoaviztAPI: https://boavizta.org and https://github.com/Boavizta/boaviztapi
   - Scope: `minWatts` / `maxWatts` compute power curves, `0.392 W/GB` DDR4/DDR5 memory coefficient, hyperscaler PUEs (AWS `~1.14`, GCP `~1.09`), Uptime Institute industry PUE (`~1.52`), EPA/EEA grid intensity factors, and `1000 kgCO2eq / 4 yr` amortized embodied server hardware emissions.
11. **Language benchmarking research**
    - Paper / Repo: https://greensoftwarelab.github.io/Energy-Languages/
    - [Controlled comparisons](https://arxiv.org/abs/2410.05460) identify runtime, implementation and hardware confounders. Ecoscan uses supplied run inventories for [workload comparisons](WORKLOAD.md).
12. **Runtime Hardware Telemetry & Measurement Companions**
    - **CNCF Kepler** (Kubernetes eBPF + RAPL + GPU NVML): https://sustainable-computing.io
    - **Scaphandre** (Rust Linux bare-metal/VM RAPL agent): https://github.com/hubblo-org/scaphandre
    - **CodeCarbon** (Python / ML CPU+GPU+RAM tracker): https://codecarbon.io
    - **PowerJoular** (Linux process/system power monitor): https://www.noureddine.org/research/joular/powerjoular

## Publishing a branch

Set `ECOSCAN_DEFAULT_BRANCH=main` or the authoritative branch name in CI before the first upload. Without it the first accepted branch becomes the default for a newly discovered repository. Include the same setting on every runner. Review repository registration separately for non-main branches.

The API receives the observation timestamp, analysis coverage, scanner release, a separate ruleset digest, and stable SHA-256 finding fingerprints. Carbon profiles include a boundary and grid source when available. A fingerprint is linkable across scans. With Git redaction and an explicit default, the payload labels branches as `redacted` or `redacted-other`. Use one consistent redaction policy per repository. With no declared default, Git redaction merges branch names.

## Hosted scanner

Configure the public Pages origin as ECOSCAN_API_URL and supply a scoped ECOSCAN_API_TOKEN through your CI secret store. Never give the scanner a Render API key, database password or proxy secret. Clear any local CA override before a public deployment. Use `ecoscan doctor --online` to check the first-hop TLS connection and allow cold starts before submission. Hosted endpoints without hybrid key exchange cannot receive strict uploads.

## Scope, delivery and measured data

Use the CLI directory for `./install.sh` or the workspace root for `./ecoscan-cli/install.sh`. A standalone source build from the CLI directory uses `cargo build --release --locked`. The release workflow packages the version in Cargo.toml and publishes only a matching v-prefixed tag. A source build can run before the first release.

```sh
ecoscan scan . --rule-pack ecoscan-rules.json --metadata-preview
ecoscan scan . --rule-pack ecoscan-rules.json --async-upload
```

The second command requires an HTTPS `ECOSCAN_API_URL` and a persistent account or scoped key. Use `ECOSCAN_API_TOKEN` and an optional `ECOSCAN_API_CA_CERT`. An accepted job prints its identifier on stderr. Check its outcome in Scans. Keep `--queue-on-failure` for synchronous delivery. A manifest is JSON such as `{"version":"pilot-1","ruleIds":["ES-PY-21","ES-PY-22"],"enforce":false}`. Save the same selection in Governance. Server configuration controls enforcement. The CLI rejects conflicting selections, duplicates, unknown IDs, inactive rules and reference-only IDs.

To upload operator measurements, add `--record-for owner/repo --window-start RFC3339 --source-id UUID --energy-error-kwh VALUE` to `ecoscan sci` with `--unit requests`. Supply a user token with write access. The observed timestamp ends the window. Reuse the same UUID only when retrying an identical sample. Without these delivery options the calculation stays local.
