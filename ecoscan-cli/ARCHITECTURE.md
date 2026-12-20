# EcoScan CLI architecture and computations

The scanner runs on the developer machine or CI runner. File analysis, scoring and report generation can finish entirely on that machine. The API receives a separate metadata envelope when publication is configured. Keep deployment and database credentials out of scanner configuration.

![The scanner discovers files, chooses detectors, evaluates policy and optionally sends a separate scan envelope.](../docs/images/scanner.svg)

[CLI guide](README.md) · [Rulebook](RULEBOOK.md) · [API ingestion](../ecoscan-api/ARCHITECTURE.md) · [Shared data flow](../ARCHITECTURE.md)

## Follow one change

Imagine a developer stages a fix to a timer in a Vue component, then makes another edit without staging it. A staged scan reads the index. A full scan sees the later edit in the working tree. The two reports can legitimately disagree.

| Decision | Implementation | Why it matters |
|---|---|---|
| Which bytes? | [Scanner](src/scanner.rs) and [component selection](src/components.rs) | Git selection and full traversal answer different questions. Only the full traversal can be published. |
| Which location? | [Vue analyzer](src/engine/vue.rs) | Embedded blocks retain locations in the original file so a reviewer can find the line. |
| Which checks? | [Registry](src/registry.rs) and [scope identity](src/scope.rs) | Filtering to `ES-VUE-04` is useful for debugging. It narrows what an absence of findings can establish. |
| Which comparison? | [Storage](src/storage.rs) | A portable baseline with a different scope digest cannot establish a like-for-like regression. |
| Which data leaves the machine? | [API client](src/api_client.rs) and [delivery queue](src/outbox.rs) | Path redaction changes display labels. Fingerprints can still connect occurrences across scans. |

## Scan delivery contract

`src/api_client.rs` maps the report to the versioned ingestion schema. New SQLite scans use UUIDv4. History-free uploads allocate one ID per invocation. Export and upload share the envelope. A repeated delivery uses the original ID and a byte-equivalent payload. The client limits publication to 10,000 findings and 16 MiB, uses a verified rustls TLS 1.3 connection restricted to X25519MLKEM768, disables scan redirects and retries transient errors at most twice. The CLI never substitutes a partial upload. Offline history lookups prioritize numeric IDs over matching UUID prefixes.

The original checks comprise ten allocation heuristics and 78 additional rules with executable examples. They are separate from the seven external reference families. See [the rule book](RULEBOOK.md). SHA-256 is provided by RustCrypto. A release sidecar is mandatory for downloads and upgrades. The release job targets macOS ARM64 and Intel, Linux x86_64 and ARM64 and Windows x86_64.

## Analysis and delivery boundaries

1. `scanner.rs` selects files and records coverage before scoring. Git staged content comes from `git cat-file`. Diff and affected scans read working-tree files. Empty and Git-scoped runs cannot replace repository telemetry. Conditional file exclusions and unsupported files affect coverage differently. Coverage is a file count, independent of detector precision.
2. `engine/vue.rs` uses the HTML grammar to split direct children into template, script and style blocks. Embedded findings retain their language and original source positions. `engine/native` uses Tree-sitter nodes for Rust, Python, TypeScript/JavaScript, Bash, SQL, HTML and Vue. Text predicates narrow structural candidates. Nodes above 64 KiB are skipped as individual candidates while their children are visited. Container, workflow and infrastructure patterns use text checks. The scanner does not resolve arbitrary types, execute build scripts or query a database for SQL plans.
3. `rules/native.inc` binds metadata, selectors, confidence and example pairs. `rules verify` checks registry consistency and examples for all declared target languages. `rules coverage` distinguishes reference entries from the paired test suite. Existing language-specific and cross-file analyzers remain active. The detector set is versioned in the cache signature alongside policy and, when required, the current UTC date.
4. `components.rs` assigns files to the deepest matching path. Configured edges and local npm/Cargo names drive a cycle-safe reverse dependency traversal. Each repository score is computed directly from its own findings. SQLite v7 writes component scores in the scan transaction and stores optional benchmark commit hashes. Component gates apply to full and affected scans. The previous full scan provides comparison scores. Partial analysis omits project-wide dead-code resolution.
5. `carbon.rs` labels modeled annual inputs and savings scenarios. `sci.rs` handles operator-supplied energy, grid provenance, embodied allocation and functional units for a single boundary. It propagates only explicit energy bounds. Presets have no observed grid timestamp. `review.rs` ranks review work without assigning measured carbon savings to individual findings.
6. `outbox.rs` stores an opt-in queue independently of history. Each row holds the destination digest, ID, original request bytes, integrity digest and queue time. Retries use TLS 1.3, fresh credentials, bounded exponential delays and jitter. The queue is local plaintext. The digest catches corruption and provides no protection against a malicious writer. Successful replay removes the row. The API deduplicates an acknowledged request if a client crashes before deletion. Replay is manual. New envelopes use the recorded history timestamp or UTC publication time and retain it on replay. Optional fields allow pre-upgrade queue entries to decode unchanged.

## 1. High-Level System Architecture

The upper half below follows local analysis. The branches after scoring identify independent outputs. A preview stops before networking and a Git selection remains local. The optional SQLite history viewer and the shared [Vue dashboard](../dashboard/README.md) read different stores.

```mermaid
flowchart LR
    CLI["CLI / Completions (src/cli.rs)"] --> Dispatch["Dispatcher (src/main.rs)"]
    Dispatch -->|"scan / fix / estimate"| Config["Config & Custom Rules (src/config.rs)"]
    Dispatch -->|"lsp (stdio JSON-RPC)"| LSP["LSP Server (src/lsp.rs)"]
    LSP --> Fixer["Auto-Fix Engine (src/fixer.rs)"]
    Dispatch -->|"fix"| Fixer

    Config --> Topo["Project Topology Classifier (src/project.rs)"]
    Config --> Walker["Parallel + Git-Diff Scanner (src/scanner.rs)"]
    Walker --> DispatchLang["Engine Router (src/engine/mod.rs)"]

    DispatchLang --> Native["Vue blocks and native syntax trees"]
    Native --> Reg
    Native --> Findings
    DispatchLang --> Lex["C/Py/SQL/YAML Lexers & Analyzers (src/engine/*.rs)"]
    Lex --> Reg["Rule Registry: 334 entries (src/registry.rs)"]
    Lex --> Findings["ScanReport (src/model.rs)"]

    Findings --> Score["Eco-Score + Quality Gate & SLOs"]
    Findings --> Carbon["Carbon, SCI & DVFS Estimator (src/carbon.rs)"]
    Carbon --> Score

    Score --> Reporters["Terminal / HTML+SVG / PR Markdown / SARIF / JSON (src/output/*.rs)"]
    Score --> Eligible{"Nonempty full scan?"}
    Eligible -->|Yes| API["Metadata ingestion"]
    API -->|Transient error and queue enabled| Queue["Private local SQLite queue"]
    Eligible -->|Yes| OTLP["OpenTelemetry OTLP/HTTP Push (src/telemetry.rs)"]
    Score --> DB["SQLite v7 Store & SHA-256 Cache (src/storage.rs)"]
    Tel["Runtime Telemetry Ingestor & Calibrator (Kepler/Scaphandre/CodeCarbon)"] --> DB

    Dispatch -->|"history / stats / diff / export"| DB
    Dispatch -->|"serve (HTTP Dashboard)"| WebUI["Local HTTP Dashboard Server (src/server.rs)"]
    DB --> WebUI
    DB --> OTLP
    DB --> Reporters
```

### Module Inventory (Actual Source Layout)

| Module | Responsibility |
|---|---|
| [`src/main.rs`](src/main.rs) | Command routing (`scan` + `--watch`/`--top`/`--otlp`, `serve`, `fix`, `suppress`, `lsp`, `audit`, `correlate` + `--calibrate`, `bench`, `compare`, `cache`, `upgrade`, `completions`, `export` + `-f otlp`/`--otlp`, `estimate`, `history` + `--clear-history`/`--prune`, `stats`, `diff`, `rules`, `explain`, `languages`, `init`), org/team attribution, Quality Gate enforcement & exit codes |
| [`src/cli.rs`](src/cli.rs) | `clap` v4.5 derive definitions, git-diff flags (`--staged`, `--changed`, `--since`), `--watch`, `--top`, `--otlp`/`--otlp-header`/`--otlp-strict`, `CacheArgs`, `BenchArgs`, `CompareArgs`, `SuppressArgs`, `UpgradeArgs`, `ServeArgs`, `--calibrate`, `--instance`, `--grid-json`, Quality Gate & SLO caps, shell completions |
| [`src/model.rs`](src/model.rs) | Domain types (`23` languages/targets), `Severity::enterprise_label`, `OrgMetadata`, `RepoTopology`, `ProjectProfile`, `QualityGatePolicy`, `BaselineFile`, `evaluate_quality_gate` |
| [`src/project.rs`](src/project.rs) | Multi-language, multi-build-system (`Cargo`, `npm`/`pnpm`/`yarn`/`bun`, `Maven`, `Gradle`, `Poetry`/`uv`, `Go`, `Composer`, `.NET`, `Flutter`/`Pub`, `Docker`, `Compose`, `Helm`, `Terraform`), framework, and Monorepo vs Single Repo detection |
| [`src/audit.rs`](src/audit.rs) | SBOM manifest & lockfile analyzer (`package.json`, `package-lock.json` v1/v2+, `pnpm-lock.yaml`, `yarn.lock`, `Cargo.toml`, `Cargo.lock`, `requirements.txt`, `poetry.lock`, `uv.lock`, `go.mod`, `go.sum`, `pubspec.yaml`, `pubspec.lock`), duplicate package detector, and SWDM v4 JS bundle CO2 auditor |
| [`src/config.rs`](src/config.rs) | Ancestor-walking `.ecoscan.toml` loader (`[carbon]`, `[organization]`, `[quality_gate]`), TOML/JSON/inline custom rule regex compiler, token/glob `IgnoreMatcher`, `ScanFilter` |
| [`src/registry.rs`](src/registry.rs) | Immutable catalog of 334 rule definitions across Creedengo (`179`), CAST (`24`), GSF & Green AI (`18`), RGESN 2024 (`7`), GWF/WSG/GR491 (`9`), GMT (`5`), AWS Sustainability (4), original checks (88) |
| [`src/cache.rs`](src/cache.rs) | Pure-Rust FIPS 180-4 SHA-256 digester, `ScanCacheBackend` trait, `InMemoryScanCache`, and incremental cache telemetry |
| [`src/scanner.rs`](src/scanner.rs) | `ignore::WalkBuilder` + `rayon` parallel scanner + incremental SHA-256 cache (`run_scan_with_cache`) + `git diff` scope resolution + baseline snapshots + cross-file call-graph & dead-code merges |
| [`src/engine/mod.rs`](src/engine/mod.rs) | Per-file rule filtering, custom rule regex evaluation, post-filter ignore matching, deterministic sorting |
| [`src/engine/common.rs`](src/engine/common.rs) | `AnalysisContext`, inline suppression (`ecoscan-ignore`), `CLexed` lexer + loop nesting depths + `brace_depths` scope-bounded variable reassignment tracking, shared CAST SQL / empty-catch / SVG / if-else helpers |
| [`src/engine/*.rs`](src/engine/mod.rs) | Language & IaC analyzers: `java`, `python`, `javascript`, `php`, `csharp`, `go_lang`, `c_cpp`, `ruby`, `html_css`, `swift`, `xml_android`, `kotlin`, `dart`, `kubernetes` (K8s/Compose/CI/Helm), `terraform`, `rust_lang`, `sql`, `dockerfile`, `shell`, 4-hop cycle-safe `call_graph`, plus `dead_code` (`GSF-09`, `GMT-04`, `WSG-3.9`) |
| [`src/fixer.rs`](src/fixer.rs) | Shared safe deterministic auto-remediation engine (`GSF-02`, `GWF-02`, `GSF-05`, `WSG-3.5`, `WSG-2.9`, `GCI36`, `RGESN-4.8`, `GMT-01`, `GCI66`, `AI-02`, `GCI89`, `AWS-SUS03-ARM`, `AWS-SUS04-LOGS`, `GCI541`) powering both CLI `fix` and IDE LSP Quick Fixes |
| [`src/suppress.rs`](src/suppress.rs) | Language-aware inline `ecoscan-ignore` insertion & root `.ecoscan.toml` `ignore = [...]` updater (`ecoscan suppress`) |
| [`src/bench.rs`](src/bench.rs) | Command micro-benchmark runner (`ecoscan bench`) measuring wall latency, kernel CPU/RSS via `/usr/bin/time`, DVFS/RAM energy (`mWh`), `mgCO2eq`, & SQLite history deltas |
| [`src/upgrade.rs`](src/upgrade.rs) | Verified release binary self-upgrader (`ecoscan upgrade`) with `.sha256` validation, offline `--archive` support, and atomic swap |
| [`src/lsp.rs`](src/lsp.rs) | JSON-RPC 2.0 over stdio Language Server (`initialize`, `didOpen`/`didChange`/`didSave`/`didClose`, `publishDiagnostics`, `codeAction` Quick Fixes & `source.fixAll.ecoscan`) with ancestor `.ecoscan.toml` & full `ScanFilter` enforcement |
| [`src/telemetry.rs`](src/telemetry.rs) | Multi-tenant `DashboardExportPayload`, `EnrichedScanEnvelope`, OpenTelemetry OTLP/HTTP JSON metrics exporter & pusher (`--otlp`, `export -f otlp`), runtime calibration variance estimator (`correlate --calibrate`), `TelemetryIngestor` trait, Kepler/Scaphandre Prometheus & CodeCarbon CSV parsers |
| [`src/server.rs`](src/server.rs) | Zero-dependency HTTP/1.1 dashboard server (`ecoscan serve`) exposing interactive SPA (`/`), filtered JSON fleet telemetry (`/api/dashboard`), and `/api/health` over SQLite |
| [`src/carbon.rs`](src/carbon.rs) | Cloud/On-Prem presets (with `aws-us`/`gcp-eu`/`azure-uk`/`azure-east` aliases), 20 Cloud VM SKUs (`--instance`) + ARM Graviton migration comparison, carbon-aware region table, side-by-side scenario comparator (`ecoscan compare`), Electricity Maps `--grid-json`, idle-vs-peak power curve, CMOS DVFS scaling, CCF RAM & PUE, Boavizta embodied amortization, SWDM v4 egress, ISO 21031 SCI, Pereira weights |
| [`src/storage.rs`](src/storage.rs) | Bundled `rusqlite` SQLite persistence (WAL mode, schema `v7` migration with `file_scan_cache`, `benchmark_runs`, cache stats/prune, `history --clear-history --prune` + `VACUUM`, `org`/`team`/`service`/`env`/`topology`/`est_savings_kwh_year` + `telemetry_samples`, batched inserts, FNV-1a fingerprinting, `export_dashboard_payload`) |
| [`src/output/*.rs`](src/output/mod.rs) | Word-wrapped `ecoCode` terminal table (adaptive `COLUMNS >= 180` layout & `--top N`), Project Topology & Quality Gate printers, Telemetry Calibration panel, Markdown PR Bot reporter, HTML5 (with Carbon/SCI cards, Eco-Score methodology, Previous-Scan comparison & inline SVG trend charts), JSON, and SARIF 2.1.0 |

---

## 2. Static Analysis Engine Pipeline

### 2.1 File Discovery & Filtering Precedence
1. **Directory Walk (`src/scanner.rs`):**
   - Built-in skipped directory names (`DEFAULT_SKIP_DIRS`): `node_modules`, `target`, `.git`, `.svn`, `.hg`, `.venv`, `venv`, `__pycache__`, `dist`, `build`, `.gradle`, `vendor`, `.idea`, `.vscode`.
   - Respects `.gitignore`, `.git/info/exclude`, `.ignore` (unless `--no-ignore`), plus `-e` / `exclude_paths` glob overrides.
   - Applies `IgnoreMatcher::is_path_ignored(path)` directly during traversal (`filter_entry`) so ignored folders are never entered.
   - Enforces `MAX_FILE_BYTES = 4 * 1024 * 1024` (4 MiB) and skips binary files containing `\0`.
2. **Language Detection (`Language::from_path` in `src/model.rs`):**
   - Exact filename hooks: `package.json` -> `JavaScript`; `Gemfile`, `Rakefile` -> `Ruby`; `Dockerfile`, `*.dockerfile`, `Dockerfile.<env>` and their `Containerfile` equivalents (excluding known code/doc extensions) -> `Dockerfile`.
   - Extension hooks: `.java`, `.py`/`.pyw`, `.js`/`.jsx`/`.mjs`/`.cjs`, `.ts`/`.tsx`/`.mts`/`.cts`, `.vue`, `.php`/`.phtml`, `.cs`, `.go`, `.c`/`.h`, `.cpp`/`.cc`/`.cxx`/`.hpp`/`.hxx`, `.rb`/`.rake`, `.html`/`.htm`, `.css`/`.scss`, `.swift`, `.xml`/`.svg`, `.kt`/`.kts`, `.dart` (excluding `.g.dart`/`.freezed.dart`), `.yaml`/`.yml`, `.tf`/`.tfvars`, `.rs`, `.sql`, `.sh`/`.bash`/`.zsh`.
3. **Rule Activation & Suppression:**
   - Filters `RULES` by `(language, status, source, min_severity, include_deprecated, include_rules, exclude_rules)`.
   - Compiles custom rules from `.ecoscan.toml` `[[custom_rules]]`, `-r <file.toml|json>`, or `-r "ID|Title|Langs|Severity|Regex|Fix"`.
   - Evaluates `IgnoreMatcher::is_rule_ignored` (matches exact uppercase rule ID or case-insensitive rule-name substring) and inline source comments (`ecoscan-ignore [RULE_ID]` on the same line or directly preceding line).

### 2.2 Lexical Parsing & Two-Pass Analyzers (`src/engine/`)
- **`CLexed` (`src/engine/common.rs`):** Single-pass scanner for C-family (`Java`, `JS/TS`, `PHP`, `C#`, `Go`, `C`, `C++`, `Swift`, `Kotlin`, `Dart`, `Rust`) code that blanks comments and string literals into `code_only` while recording literal coordinates and loop nesting depths (`loop_depths`).
- **`PyLexed` (`src/engine/python.rs`) & Ruby Block Lexer (`src/engine/ruby.rs`):** Track indentation/block depths, comments, SQL string literals, loop scopes, and `torch.no_grad()` / ActiveRecord N+1 calls.
- **`kubernetes.rs` (`yaml_rust2`) & `terraform.rs`:** Inspect Kubernetes workloads, Docker Compose manifests, GitHub Actions/GitLab CI workflows (`CI-01..03`), Helm `values.yaml` (`HELM-01`), AWS Well-Architected K8s/IaC (`AWS-SUS02-K8S`, `AWS-SUS03-ARM`, `AWS-SUS04-LOGS`, `AWS-SUS04-NET`), and Terraform HCL `.tf` resources (`TF-01..04`).
- **Cross-File Call-Graph N+1 Resolver (`src/engine/call_graph.rs`):** Two-pass analyzer integrated into `scanner.rs`: Pass 1 extracts non-test function/method DB/HTTP/AI I/O sinks (`defs`) and loop call sites (`loop_calls`) across all scanned files; Pass 2 resolves cross-file `(File A loop -> helper_fn()) -> (File B helper_fn() -> DB/HTTP/AI sink)` into `CALLGRAPH-N1` findings.

---

## 3. Mathematical & Computation Formulas

### 3.1 Normalized Eco-Health Score (`ScanReport::compute_eco_score_with_lines`, `src/model.rs`)

EcoScan computes a **0–100 composite Eco-Score** grounded in **ISO/IEC 25010** software maintainability/efficiency norms and the **SonarQube SQALE Technical Debt Model**, paired with exponential asymptotic decay so scores remain scale-invariant across small microservices and large monorepos while distinguishing severity concentration from engineering remediation burden.

#### Severity Penalty Weights ($w_i$)

| Severity | Weight $w_i$ | Enterprise Tier | Remediation Default (Custom) | SARIF Level |
|---|---:|---|---:|---|
| `CRITICAL` | `10.0` | `CRITICAL` | `10 min` | `error` |
| `MAJOR` | `5.0` | `HIGH` | `10 min` | `error` |
| `MINOR` | `2.0` | `MEDIUM` | `10 min` | `warning` |
| `INFO` | `0.5` | `LOW` | `10 min` | `note` |

#### 1. Surface-Normalized Weighted Penalty Density ($S_{\text{density}}$)

Let $F = \text{files\_scanned}$ and $L = \text{lines\_scanned}$ (using $50 \cdot F$ as effective LoC if only file count is provided). If $F = 0$ or $N = 0$ findings, EcoScan assigns $(100.0, \text{"A+"})$ with all pillar sub-scores equal to `100.0`.

$$\text{SurfaceNorm}(F, L) = \max\!\left(0.6 \cdot F + 0.4 \cdot \frac{L}{100.0},\; 1.0\right)$$

$$P = \sum_{i=1}^{N} w_i \qquad D_{\text{pen}} = \frac{P}{\text{SurfaceNorm}(F, L)}$$

$$S_{\text{density}} = 100.0 \cdot \exp(-0.115 \cdot D_{\text{pen}})$$

#### 2. SQALE Technical Debt Effort Ratio ($S_{\text{debt}}$)

Following the industry **SQALE convention** ($30\text{ min}$ development baseline per LoC, floored cleanly for minimal configurations):

$$T_{\text{rem}} = \sum_{i=1}^{N} \text{remediation\_minutes}_i \qquad T_{\text{dev}} = \max(30.0 \cdot L,\; 120.0 \cdot F,\; 300.0)$$

$$\text{EDR} = \frac{T_{\text{rem}}}{T_{\text{dev}}} \qquad \text{EDR}\% = 100.0 \cdot \text{EDR}$$

$$S_{\text{debt}} = 100.0 \cdot \exp(-4.0 \cdot \text{EDR})$$

| SQALE Rating | Effort Debt Ratio ($\text{EDR}\%$) | Interpretation |
|---|---|---|
| `A` | $\text{EDR}\% \le 5.0\%$ | Optimal sustainability debt |
| `B` | $5.0\% < \text{EDR}\% \le 10.0\%$ | Low remediation burden |
| `C` | $10.0\% < \text{EDR}\% \le 20.0\%$ | Moderate technical waste |
| `D` | $20.0\% < \text{EDR}\% \le 50.0\%$ | Significant sustainability debt |
| `E` | $\text{EDR}\% > 50.0\%$ | Severe sustainability debt |

#### 3. Composite Eco-Score, Letter Grades & Sustainability Pillars

$$\text{EcoScore} = \text{round}_1\!\left(\operatorname{clamp}\!\big(0.70 \cdot S_{\text{density}} + 0.30 \cdot S_{\text{debt}},\; 0.0,\; 100.0\big)\right)$$

| Grade | Eco-Score Range | Operational Meaning |
|---|---|---|
| `A+` | $\ge 95.0$ | Exemplary / spotless static green hygiene |
| `A` | $85.0 \le \text{EcoScore} < 95.0$ | Strong sustainability efficiency |
| `B` | $75.0 \le \text{EcoScore} < 85.0$ | Good posture with targeted optimization opportunities |
| `C` | $60.0 \le \text{EcoScore} < 75.0$ | Moderate energy, SQL, or payload waste |
| `D` | $40.0 \le \text{EcoScore} < 60.0$ | Elevated sustainability debt; prioritize refactoring |
| `F` | $< 40.0$ | Critical waste concentration across hotspots |

Each scan also computes independent **domain pillar scores** ($S_{\text{pillar},k} = 100.0 \cdot \exp(-0.18 \cdot P_k / \text{SurfaceNorm})$) across four sustainability buckets (`Compute & AI`, `Data & Memory`, `Web & Network`, and `Cloud & Mobile`).

> [!NOTE]
> Each nonempty `ecoscan scan` report includes a model of the energy/CO2 footprint (`estimate_carbon_impact`, defaulting to `--profile onprem` unless overridden) so Total Energy Used (`kWh/yr`), Avoidable Energy Waste (`kWh/yr`), CO2 Emissions (`kgCO2eq/yr`), and ISO/IEC 21031 SCI are always surfaced on screen and persisted into SQLite for scan-to-scan comparisons (`--carbon` additionally expands the full utilization curve, Pereira language table, ARM64 migration advisor, and cloud region matrix).

---

### 3.2 CPU Power Under Idle, Active Load & DVFS Scaling (`src/carbon.rs`)

CMOS processor power consists of a static/idle floor ($P_{\text{min}}$ — leakage + uncore + fans/standby observed by Barroso & Hölzle / SPECpower) plus dynamic switching power $P_{\text{dyn}} \propto C \cdot V^2 \cdot f$. Under Dynamic Voltage and Frequency Scaling (DVFS), supply voltage scales sub-linearly with clock ratio $f \in [0.3, 1.3]$, modeled cleanly as $f^{2.4}$ across utilization $u = \operatorname{clamp}(\text{cpu\_util\_pct}/100, 0, 1)$:

$$P_{\text{cpu}}(u, f) = P_{\text{min}} + u \cdot \max(P_{\text{max}} - P_{\text{min}}, 0) \cdot f^{2.4}$$

Allocated RAM power uses the Cloud Carbon Footprint DDR4/DDR5 coefficient (`CCF_RAM_WATTS_PER_GB = 0.392 W/GB`):

$$P_{\text{ram}} = \text{ram\_gb} \times 0.392$$

Total IT hardware power and facility power (accounting for cooling/lighting via PUE):

$$P_{\text{IT}}(u, f) = P_{\text{cpu}}(u, f) + P_{\text{ram}}$$

$$P_{\text{facility}}(u, f) = P_{\text{IT}}(u, f) \times \text{PUE}$$

Idle overhead percentage relative to peak IT draw:

$$\text{IdleOverhead\%} = \frac{P_{\text{min}} + P_{\text{ram}}}{P_{\text{max}} + P_{\text{ram}}} \times 100$$

---

### 3.3 Built-in Deployment Profiles (`DeploymentProfile::from_preset`, `src/carbon.rs`)

| Preset Key | Environment | PUE | Grid Intensity $I$ ($\text{gCO}_2\text{eq/kWh}$) | $P_{\text{min}}$ (W) | $P_{\text{max}}$ (W) | RAM (GB) | CPU Util (%) | Resource Share | Source Basis |
|---|---|---:|---:|---:|---:|---:|---:|---:|---|
| `onprem` | Company On-Prem Host | `1.52` | `494.00` | `95.0` | `220.0` | `32.0` | `25%` | `1.0000` | Uptime Institute PUE, Ember/SWDM v4, SPECpower/CCF |
| `aws-us-east-1` | AWS US East (N. Virginia) | `1.14` | `415.76` | `3.5` | `14.0` | `8.0` | `30%` | `0.0625` | CCF AWS fleet PUE & EPA eGRID US-SERC |
| `aws-eu-west-3` | AWS Europe (Paris) | `1.14` | `52.00` | `3.5` | `14.0` | `8.0` | `30%` | `0.0625` | CCF AWS & EEA France factor |
| `aws-eu-north-1` | AWS Europe (Stockholm) | `1.14` | `8.00` | `3.5` | `14.0` | `8.0` | `30%` | `0.0625` | CCF AWS & EEA Sweden factor |
| `aws-ap-south-1` | AWS Asia Pacific (Mumbai) | `1.14` | `708.00` | `3.5` | `14.0` | `8.0` | `30%` | `0.0625` | CCF AWS & India grid factor |
| `gcp-europe-north1` | GCP Finland | `1.09` | `26.00` | `3.5` | `14.0` | `8.0` | `30%` | `0.0625` | Google Cloud trailing PUE `1.09` |
| `azure-eastus` | Azure East US | `1.18` | `415.76` | `3.5` | `14.0` | `8.0` | `30%` | `0.0625` | Hyperscaler PUE & EPA eGRID |

Default hardware lifecycle parameters: `embodied_kg_total = 1000.0 kgCO2eq`, `lifespan_years = 4.0`, `io_bound_fraction = 0.60`, `monthly_requests = 1,000,000`, `monthly_payload_gb = 50.0`.

---

### 3.4 Annual energy and software carbon intensity

The [GSF SCI specification](https://sci.greensoftware.foundation/) defines the rate as operational plus allocated embodied emissions per functional unit. EcoScan uses 1,000 application requests. For monthly modeled traffic `N`, use `R = 12 × N / 1,000` even for workloads below 1,000 annual requests. An empty workload has no defined intensity.

- Compute kWh derives from modeled facility watts × 8,760 hours / 1,000. The profile includes PUE.
- Operational energy `E` adds the operational network term to compute electricity. `O = E × I` in grams for a grid intensity `I` in g CO₂e/kWh.
- Embodied grams `M` allocate the server lifetime footprint by reporting period and reserved resource share, plus the profile's network embodied term. Never count the latter a second time as operating electricity.
- `SCI = (O + M) / R`. The wire model carries `operationalKwh`, `operationalKg`, `embodiedKg`, `gridGPerKwh`, `annualRequests`, profile, PUE and the energy scenario. The provider checks units and recomputes the rate.
- The implemented network factors are assumptions from `src/carbon.rs`. Treat them as scenarios. Defaults cannot establish energy use, actual carbon savings or ISO conformance for an unmeasured deployment.

### 3.5 Cross-Language Energy Benchmarks (`Pereira et al.`, SLE 2017)

`language_energy_profile` maps scanned languages to peer-reviewed hardware-RAPL ratios relative to `C = 1.00`, damped by `io_bound_fraction` ($\alpha_{\text{IO}} \in [0, 0.95]$) so I/O-waiting apps do not over-predict pure CPU micro-benchmark differences:

$$\text{CPU}_{\text{component}} = 1.0 + (\max(\text{EnergyRatio}, 1.0) - 1.0)^{0.35} \times 0.25$$

$$\text{EffectiveMultiplier} = (1 - \alpha_{\text{IO}}) \cdot \text{CPU}_{\text{component}} + \alpha_{\text{IO}} \cdot 1.0$$

Built-in ratios (`energy_ratio_vs_c` / `time_ratio_vs_c`):
- **C (Baseline):** `1.00x` / `1.00x`
- **Rust:** `1.03x` / `1.04x`
- **C++:** `1.34x` / `1.56x`
- **Java:** `1.98x` / `1.89x`
- **C#:** `2.14x` / `1.56x`
- **Kotlin (JVM est.):** `2.20x` / `2.05x`
- **Swift:** `2.37x` / `2.20x`
- **Dart / Flutter:** `2.10x` / `2.00x`
- **Go:** `2.83x` / `3.23x`
- **JavaScript (Node V8):** `6.52x` / `4.45x`
- **TypeScript (V8):** `21.50x` / `20.40x`
- **PHP:** `29.75x` / `27.60x`
- **Ruby (MRI):** `69.91x` / `59.34x`
- **Python (CPython):** `75.88x` / `71.90x`
- **SQL / Shell / Terraform:** `1.25x` / `1.25x` | **HTML / CSS / Vue / XML / K8s / Dockerfile:** `1.00x`

### 3.5b Instance SKUs (`--instance`), ARM Graviton Comparison & Carbon-Aware Regions
`DeploymentProfile::apply_instance` resolves 20 cloud VM SKUs (`t3`, `t4g`, `m5`, `m6i`, `m7g`, `c6i`, `c7g`, `r6i`, `n2-standard-4`, `t2a-standard-4`, `Standard_D4s_v5`, `g5.xlarge`) grounded in CCF/Boavizta vCPU/RAM/embodied curves, automatically computing:
- **ARM64 / Graviton Migration Savings (`InstanceMigrationAdvice`):** Re-evaluates identical workload CO2eq using `t4g`/`m7g`/`c7g`/`t2a-standard` TDP + embodied profiles.
- **Carbon-Aware Cloud Region Table (`RegionCarbonAlternative`):** Evaluates annual CO2eq delta across `aws-eu-north-1` (`8 g`), `gcp-europe-north1` (`26 g`), `aws-eu-west-3` (`52 g`), `aws-us-east-1` (`415.76 g`), and `aws-ap-south-1` (`708 g`), plus optional Electricity Maps `--grid-json` input.

### 3.5c Dependency SBOM & JS Bundle Carbon Auditor (`ecoscan audit`, `src/audit.rs`)
Inspects `package.json`, `package-lock.json`, `Cargo.toml`, `Cargo.lock`, and `requirements.txt` to detect multiple installed versions (`duplicate_packages`), heavy client packages (`moment`, `lodash`, `aws-sdk`, `jquery`, `core-js`, `chart.js`, `axios`), and SWDM v4 cold page-load transfer emissions:
$$\text{gCO}_2\text{eq}_{1\text{k}} = \left(\frac{\text{Bundle}_{\text{kB}}}{1024 \cdot 1024}\right) \times 1000 \times 0.300 \times I$$

---

### 3.6 Code Optimization Savings Estimation Model (`estimate_carbon_impact`)

Findings are grouped into four orthogonal, bounded waste buckets weighted by severity (`Critical = 0.08`, `Major = 0.045`, `Minor = 0.02`, `Info = 0.008`):

1. `cpu_pct`: `AlgorithmCpu`, `ErrorHandling` (capped at `0.45`)
2. `sql_pct`: `DatabaseSql` (capped at `0.45`)
3. `net_pct`: `NetworkPayload`, `WebDomCss`, `AiCompute` (capped at `0.55`)
4. `infra_pct`: `CloudContainer`, `MemoryLeak`, `MobileBattery` (capped at `0.40`)

Let $s_{\text{dyn}} = \frac{\max(P_{\text{cpu}} - P_{\text{min}}, 0)}{\max(P_{\text{IT}}, 1)}$ and $s_{\text{idle}} = 1 - s_{\text{dyn}}$:

$$\text{ComputeSavingsFrac} = \min\!\Big(s_{\text{dyn}} \cdot \min(0.65 \cdot \text{cpu\_pct} + 0.50 \cdot \text{sql\_pct},\; 0.55) + s_{\text{idle}} \cdot \min(0.70 \cdot \text{infra\_pct},\; 0.40),\; 0.55\Big)$$

$$\text{NetworkSavingsFrac} = \min(\text{net\_pct},\; 0.60)$$

$$\text{kWhSaved} = E_{\text{compute}} \cdot \text{ComputeSavingsFrac} + E_{\text{net}} \cdot \text{NetworkSavingsFrac}$$

$$\text{CO2Saved} = \min\!\left(\frac{\Delta E_{\text{compute}} \cdot I}{1000} + \frac{\Delta E_{\text{net}} \cdot I}{1000} + M_{\text{hw}} \cdot \min(0.50 \cdot \text{infra\_pct},\; 0.35),\; C_{\text{total}}\right)$$

---

## 4. SQLite Persistent Storage & Incremental Cache Schema (`v7`, `src/storage.rs`)

The incremental scan key includes a SHA-256 digest of the serialized built-in rule catalog, computed once per process, plus the package version and filter settings. Catalog changes invalidate old findings even during local development. For an analyzer change that leaves metadata unchanged, bump the version or run `scan --no-cache`.

EcoScan embeds **SQLite** statically via `rusqlite = { version = "0.41", features = ["bundled"] }` configured with `PRAGMA foreign_keys = ON`, `PRAGMA busy_timeout = 5000`, `PRAGMA journal_mode = WAL`, and `PRAGMA synchronous = NORMAL`. Default DB path resolution: `--db <PATH>` -> `.ecoscan.toml` `history_db` -> `$ECOSCAN_DB` -> `$XDG_DATA_HOME/ecoscan/history.db` -> `$HOME/.ecoscan/history.db`. Schema migrations automatically upgrade v1 -> v2 -> v3 (`telemetry_samples` + multi-tenant columns) -> v4 (`est_savings_kwh_year`) -> v5 (`file_scan_cache` keyed by `(canonical_root, rel_path, filter_hash)`, inspected/pruned via `ecoscan cache stats|prune|clear`) -> v6 (`benchmark_runs` for `ecoscan bench --compare-last`, plus `ecoscan history --clear-history --prune` lifecycle compaction with `VACUUM`) -> v7 (component scores and benchmark Git commits).

```mermaid
erDiagram
    projects ||--o{ scans : tracks
    projects ||--o{ telemetry_samples : observes
    scans ||--o{ scan_findings : contains
    scans ||--o{ scan_language_stats : aggregates
    scans ||--o{ scan_framework_stats : aggregates
    scans ||--o{ scan_category_stats : aggregates
    scans ||--o{ scan_file_hotspots : identifies

    projects {
        INTEGER id PK
        TEXT canonical_root UK
        TEXT name
        TEXT git_remote
        TEXT first_seen_at
        TEXT last_seen_at
    }
    scans {
        INTEGER id PK
        TEXT scan_uuid UK
        INTEGER project_id FK
        TEXT ecoscan_version
        TEXT started_at
        INTEGER started_at_unix
        TEXT target_path
        INTEGER duration_ms
        INTEGER files_scanned
        INTEGER lines_scanned
        INTEGER total_issues
        REAL eco_score
        TEXT eco_grade
        TEXT git_commit
        TEXT cloud_profile
        REAL est_kwh_year
        REAL est_co2_kg_year
        REAL est_savings_kg_year
        REAL est_savings_kwh_year
        REAL sci_g_per_1k_req
        TEXT org_name
        TEXT team_name
        TEXT service_name
        TEXT environment
        TEXT repo_topology
        TEXT project_type
        INTEGER quality_gate_passed
    }
    scan_findings {
        INTEGER id PK
        INTEGER scan_id FK
        TEXT fingerprint
        TEXT rule_id
        TEXT severity
        TEXT file_path
        INTEGER row_num
        INTEGER col_num
    }
    telemetry_samples {
        INTEGER id PK
        INTEGER project_id FK
        TEXT org_name
        TEXT team_name
        TEXT service_name
        TEXT environment
        TEXT source_kind
        INTEGER observed_at_unix
        REAL watts
        REAL cpu_util_pct
        REAL ram_gb
        REAL energy_kwh
        REAL co2_grams
        TEXT labels_json
    }
```

### Fingerprint Stability, Batched Writes & Telemetry Readiness
- **Finding Fingerprint (`finding_fingerprint`):** 64-bit FNV-1a hash (`0xcbf29ce484222325` offset basis, prime `0x0100000001b3`) over `rule_id | rel_file_path | snippet.trim()`. Keeping row numbers out of the fingerprint ensures edits that merely shift line numbers remain tracked as `persistent` rather than false `new`/`resolved` churn in `ecoscan diff`, `record_scan_full` deltas, and portable `--baseline` JSON snapshots.
- **Batched Multi-Row Inserts:** `insert_batched_rows` chunks up to `400` rows per multi-row parameterized `INSERT INTO ... VALUES (...), (...)` within a single transaction (`tx.commit()`), eliminating N+1 loop executes.
- **Indexes:** `idx_scans_project_time`, `idx_scans_org_team`, `idx_findings_scan`, `idx_findings_rule`, `idx_findings_fingerprint`, `idx_findings_file`, `idx_telemetry_org_team_time`.
- **Company Dashboard & Future Telemetry:** Every scan row stores `org_name`, `team_name`, `service_name`, `environment`, `repo_topology`, `project_type`, and `quality_gate_passed`. `ecoscan export` serializes a `DashboardExportPayload` aggregating organization/team/service health plus recent `telemetry_samples` harvested via the `TelemetryIngestor` trait (e.g., CNCF Kepler / Scaphandre / CodeCarbon / OpenTelemetry collectors).

---

## 5. Distribution, Developer Experience & Enterprise CI/CD Gates

- The [CLI installer](install.sh) checks release archives against SHA-256 sidecars. Missing or unverifiable checksums stop a downloaded install. The [release workflow](../.github/workflows/cli-release.yml) targets macOS ARM64 and Intel, Linux x86_64 musl and ARM64 GNU, and Windows x86_64. The [root workflow](../.github/workflows/ci.yml) checks pull requests on Linux. Nested CLI workflows are standalone examples. See the [license](LICENSE) for distribution terms.
- **IDE Integration (`ecoscan lsp`), Auto-Fix (`ecoscan fix`), Local Dashboard (`ecoscan serve`), OTLP Push (`--otlp`), & Shell Completions (`ecoscan completions`):** Stdio JSON-RPC 2.0 server respects ancestor `.ecoscan.toml` ignores and provides Quick Fixes + `source.fixAll.ecoscan` backed by `crate::fixer`. Teams can browse multi-repo fleet trends via `ecoscan serve` (`127.0.0.1:8787`), push live OpenTelemetry OTLP/HTTP JSON metrics (`ecoscan.eco_score`, `ecoscan.sqale.debt_ratio`, `ecoscan.issues.count`, `ecoscan.remediation.effort`, `ecoscan.quality_gate.passed`, `ecoscan.energy.*`, `ecoscan.carbon.*`) via `--otlp` or `export -f otlp --otlp`, calibrate predictions with `correlate --calibrate`, and emit native completions via `clap_complete`.
- **Turnkey CI/CD & Pre-Commit ([`action.yml`](action.yml), [`.github/workflows/ecoscan-pr.yml`](.github/workflows/ecoscan-pr.yml), [`.pre-commit-hooks.yaml`](.pre-commit-hooks.yaml)):** Supports git-diff PR scanning (`--staged`, `--changed`, `--since <REF>`), enterprise Quality Gates & SLOs (`--max-critical`, `--max-high`, `--max-medium`, `--max-low`, `--max-total`, `--max-per-rule`, `--max-rule ID=N`, `--min-score`, `--max-sci`, `--fail-on-regression`, `--baseline`), sticky Markdown PR comments, SARIF Code Scanning upload, and HTML reports with inline SVG score trend charts.
- **Self-Scan Gate (`self_scan_src_has_zero_issues` in [`tests/integration_tests.rs`](tests/integration_tests.rs)):** Runs `ecoscan` against its own `src/` directory on every `cargo test` run and enforces `0` sustainability findings alongside `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`.

## Provider compatibility

The synchronous endpoint remains the native uploader default. The optional server-side job API is independent of the SQLite outbox. The fingerprint hashes rule ID, repository-relative file and trimmed snippet with NUL separators. Moving the same code within a file keeps its identity. Equal snippets can have multiple occurrences. Redaction replaces visible paths after hashing, so a fingerprint remains linkable. The payload never includes the raw snippet.

## Cloud boundary

The native client verifies the public Pages hostname using its normal public roots. No service credential for the Pages-to-Render connection is embedded in the scanner. The client can validate only its own TLS hop. Provider termination and database verification are documented in the [workspace architecture](../ARCHITECTURE.md).

## Comparable runs

![A feature branch, component and older observation preserve history without replacing the latest eligible repository score.](../docs/images/promotion.svg)

| Identifier | Changes when | Use |
|---|---|---|
| `ecoscanVersion` | The installed release changes | Identify the binary that created the report. |
| `rulesetVersion` | Inputs to the scope digest change | Check comparability across rule selections. |
| `rulePackVersion` | The publisher chooses a different manifest version | Check the organization's expected selection and IDs. |
| `scanId` | A new submission is created | Preserve it on an identical retry. |
| `methodologyVersion` | The model version changes | Separate carbon calculation series. |

The SQLite history fingerprint described above is local. The upload client builds its own SHA-256 identifier. Use the published fingerprint when matching API occurrences and keep the local identifier with its SQLite database.

[Scope selection](src/scope.rs) canonicalizes the scan root against Git. Redaction hashes the component label. Outside a Git checkout, a directory is treated as its own root. SQLite deltas and new baselines use the rule and path digest. Changed-file gates can compare additions with a matching full baseline when generated paths are excluded. Partial scans never replace a full snapshot. Missing or oversized files prevent repository promotion. Legacy baselines without a digest remain readable.

The JavaScript and TypeScript resolver respects static package import bindings. The Rust call graph partitions summaries by nearest Cargo manifest and skips unresolved receiver calls, function-valued parameters, ambiguous sink targets and recognized worker loops. The resolver is heuristic. Regression fixtures cover both same-crate positive cases and cross-crate negatives. The registry counts remain 334 entries, 307 IDs and 78 paired native examples.
