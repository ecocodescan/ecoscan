use clap::{ArgAction, Args, Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "ecoscan",
    disable_version_flag = true,
    about = "Ecoscan (ecoCode Engine) — Multi-language sustainability analyzer, quality gate & SQLite history",
    long_about = "Ecoscan scans source repositories against curated green software rulebooks (Creedengo/ecoCode, CAST Highlight, Green Software Foundation, RGESN 2024, Green Web Foundation / W3C WSG, Green Metrics Tool, and custom rules), enforces CI/CD quality gates and SLOs, provides IDE LSP diagnostics & auto-fixes, and stores company/team scan history in SQLite."
)]
pub struct Cli {
    /// Print Ecoscan and ecoCode engine version information
    #[arg(short = 'v', long = "version", global = true, action = ArgAction::SetTrue)]
    pub version: bool,

    /// Ignore findings by rule ID, rule name substring, file name, or folder (repeatable or comma-separated)
    #[arg(short = 'i', long = "ignore", global = true, value_delimiter = ',')]
    pub ignore: Vec<String>,

    /// Select built-in rule ID(s) (e.g. GCI74,CAST-06), load custom rules file (.toml/.json), or define inline rule ("ID|TITLE|LANGS|SEV|REGEX|FIX")
    #[arg(short = 'r', long = "rule", global = true)]
    pub rules: Vec<String>,

    /// Generate a detailed standalone HTML report (defaults to ecoscan-report.html if path omitted)
    #[arg(long = "html", global = true, num_args = 0..=1, default_missing_value = "ecoscan-report.html")]
    pub html: Option<PathBuf>,

    /// SQLite scan history database path (defaults to $ECOSCAN_DB env var or ~/.ecoscan/history.db)
    #[arg(long = "db", global = true)]
    pub db: Option<PathBuf>,

    /// Skip recording this scan into the SQLite history database
    #[arg(long = "no-history", global = true)]
    pub no_history: bool,

    /// Organization identifier saved with scans for company-wide dashboards
    #[arg(long = "org", global = true)]
    pub org: Option<String>,

    /// Team identifier saved with scans for team-level analytics
    #[arg(long = "team", global = true)]
    pub team: Option<String>,

    /// Service / application name attribution
    #[arg(long = "service", global = true)]
    pub service: Option<String>,

    /// Deployment environment label (e.g. production, staging, dev)
    #[arg(long = "env", global = true)]
    pub env_name: Option<String>,

    /// Disable colored terminal output
    #[arg(long = "no-color", global = true)]
    pub no_color: bool,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Inspect or retry local metadata deliveries
    Publish {
        #[command(subcommand)]
        action: PublishAction,
        #[arg(long, global = true)]
        queue_dir: Option<PathBuf>,
    },
    /// Calculate empirical rule precision and held-out energy accuracy from a validation file
    Evidence {
        #[arg(long)]
        input: PathBuf,
    },
    /// Rank remediation work by severity and effort, with optional reviewed precision
    Plan {
        /// Validation records from the same rule version and population
        #[arg(long)]
        evidence: Option<PathBuf>,
        #[arg(default_value = ".")]
        path: PathBuf,
    },
    /// Calculate SCI from supplied energy, grid intensity and allocated embodied emissions
    Sci(crate::sci::Inputs),
    /// Account for time-varying electricity and workload. Ask questions or use --input FILE
    Measure(crate::measure::Args),
    /// Compare deployment inventories at equal offered RPS with latency and failure limits
    Workload {
        /// Read a study file instead of answering the comparison questions
        #[arg(long)]
        input: Option<PathBuf>,
    },
    /// Join Kubernetes workloads to scaling policies across rendered YAML files and inspect Compose
    Capacity {
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// Validate configuration, detector examples and TLS. Opt into API health checks.
    Doctor {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        online: bool,
    },
    /// Recursively scan a folder, file, or git diff for sustainability issues and enforce quality gates
    Scan(Box<ScanArgs>),
    /// Estimate cloud/server energy (kWh), CO2eq, ISO 21031 SCI, idle-vs-peak curve, and optimization savings
    Estimate(EstimateArgs),
    /// Safely auto-remediate supported deterministic eco findings (`--dry-run` previews diffs)
    Fix(FixArgs),
    /// Start an IDE Language Server (JSON-RPC 2.0 over stdio) with live diagnostics & Quick Fixes
    Lsp,
    /// Generate shell tab-completion scripts (bash, zsh, fish, powershell, elvish)
    Completions(CompletionsArgs),
    /// Audit dependencies/SBOM, lockfile duplicates, and SWDM v4 JS bundle carbon footprint
    Audit(AuditArgs),
    /// Ingest Kepler/Scaphandre Prometheus or CodeCarbon CSV telemetry and correlate with scans
    Correlate(CorrelateArgs),
    /// Export company/team dashboard JSON or OpenTelemetry OTLP metrics from SQLite scan history
    Export(ExportArgs),
    /// Start an interactive local web dashboard server backed by SQLite history
    Serve(ServeArgs),
    /// View past scans stored in SQLite, inspect/export a past scan, or prune history
    History(HistoryArgs),
    /// Show longitudinal sustainability statistics and trends from SQLite scan history
    Stats(StatsArgs),
    /// Compare findings and Eco-Score between two stored scans (defaults to last two scans)
    Diff(DiffArgs),
    /// List supported sustainability rules across all frameworks
    Rules(RulesArgs),
    /// Explain a specific rule ID, its environmental impact, and remediation
    Explain(ExplainArgs),
    /// List supported languages, file extensions, and rule counts
    Languages,
    /// Initialize starter configuration (.ecoscan.toml)
    Init(InitArgs),
    /// Inspect, prune, or clear SQLite incremental SHA-256 file cache entries
    Cache(CacheArgs),
    /// Benchmark runtime latency, memory RSS, estimated energy (mWh), and CO2eq of any command
    Bench(BenchArgs),
    /// Compare deployment scenarios (cloud regions, x86 vs ARM SKUs, grids, and runtimes)
    Compare(CompareArgs),
    /// Insert inline `ecoscan-ignore` suppression comments or update `.ecoscan.toml` ignores
    Suppress(SuppressArgs),
    /// Self-upgrade `ecoscan` from GitHub Releases or a verified offline `.tar.gz`/binary archive
    Upgrade(UpgradeArgs),
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq, Default)]
pub enum OutputFormat {
    /// Clean ecoCode terminal table (Rule ID, Rule Name, Issue Type, Suggested Fix, File, Row, Col)
    #[default]
    Terminal,
    /// Verbose multi-line terminal view with code context and references
    Detailed,
    /// One-line grep/IDE style output
    Compact,
    /// Machine-readable JSON report (includes project profile, quality gate, and carbon metadata)
    Json,
    /// GitHub / IDE SARIF 2.1.0 report
    Sarif,
    /// GitHub / GitLab Pull Request comment Markdown summary
    Markdown,
    /// Standalone interactive HTML report
    Html,
}

#[derive(Debug, Clone, Args, Default)]
pub struct ScanArgs {
    /// Apply a pinned JSON organization rule manifest exported by Governance
    #[arg(long, conflicts_with = "watch")]
    pub rule_pack: Option<PathBuf>,
    /// Submit to the durable API job queue and print the job ID on stderr
    #[arg(long, conflicts_with_all=["watch","queue_on_failure","metadata_preview"])]
    pub async_upload: bool,
    /// Expand --changed or --since to components and their dependents
    #[arg(long,conflicts_with_all=["watch","staged"])]
    pub affected: bool,
    /// Print only the ingestion payload and disable all network exports
    #[arg(long,conflicts_with_all=["watch","queue_on_failure","api_strict","otlp_strict"])]
    pub metadata_preview: bool,
    /// Replace repository-relative paths with opaque labels in API metadata
    #[arg(long)]
    pub redact_paths: bool,
    /// Omit the commit and replace the branch in API metadata
    #[arg(long)]
    pub redact_git: bool,
    /// Require a configured API endpoint
    #[arg(long, conflicts_with = "metadata_preview")]
    pub publish: bool,
    /// Persist retryable delivery failures locally
    #[arg(long)]
    pub queue_on_failure: bool,
    #[arg(long)]
    pub queue_dir: Option<PathBuf>,
    /// Select enterprise, frontend, backend or ai policy
    #[arg(long)]
    pub policy_pack: Option<String>,
    /// Show file coverage and reasons for skipped paths
    #[arg(long)]
    pub coverage: bool,
    /// Minimum percentage of discovered files analyzed (0..100)
    #[arg(long)]
    pub min_coverage: Option<f64>,
    /// File or directory path to scan (defaults to current directory '.')
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Scan only git-staged files (ideal for pre-commit hooks)
    #[arg(long = "staged")]
    pub staged: bool,

    /// Scan only modified/staged/untracked git working-tree files
    #[arg(long = "changed")]
    pub changed: bool,

    /// Scan files changed relative to a git ref (e.g. origin/main or HEAD~1)
    #[arg(long = "since")]
    pub since: Option<String>,

    /// Filter languages (comma-separated: java,python,js,ts,php,csharp,go,c,cpp,ruby,html,css,swift,xml,kotlin,dart,kubernetes,terraform,rust,sql,dockerfile,shell)
    #[arg(short = 'l', long = "lang", value_delimiter = ',')]
    pub languages: Vec<String>,

    /// Filter rule maturity status (comma-separated: approved,in-progress,open-pr,all)
    #[arg(short = 's', long = "status", value_delimiter = ',')]
    pub statuses: Vec<String>,

    /// Filter rule frameworks/sources (comma-separated: creedengo,cast,gsf,rgesn,gwf,wsg,gr491,gmt,aws-sus,custom,all)
    #[arg(long = "source", value_delimiter = ',')]
    pub sources: Vec<String>,

    /// Minimum severity to report (info/low, minor/medium, major/high, critical)
    #[arg(long = "severity")]
    pub min_severity: Option<String>,

    /// Exclude specific rule IDs (comma-separated)
    #[arg(long = "exclude-rule", value_delimiter = ',')]
    pub exclude_rules: Vec<String>,

    /// Include rules marked deprecated for specific languages
    #[arg(long = "include-deprecated")]
    pub include_deprecated: bool,

    /// Output format
    #[arg(short = 'f', long = "format", value_enum, default_value_t = OutputFormat::Terminal)]
    pub format: OutputFormat,

    /// Extra glob patterns to exclude (repeatable)
    #[arg(short = 'e', long = "exclude")]
    pub exclude: Vec<String>,

    /// Do not respect .gitignore / .ignore files
    #[arg(long = "no-ignore")]
    pub no_ignore: bool,

    /// Exit non-zero (1) if any finding meets or exceeds severity (critical, high/major, medium/minor, low/info)
    #[arg(long = "fail-on")]
    pub fail_on: Option<String>,

    /// Quality Gate: maximum allowed CRITICAL issues
    #[arg(long = "max-critical")]
    pub max_critical: Option<usize>,

    /// Quality Gate: maximum allowed HIGH (Major) issues
    #[arg(long = "max-high", alias = "max-major")]
    pub max_high: Option<usize>,

    /// Quality Gate: maximum allowed MEDIUM (Minor) issues
    #[arg(long = "max-medium", alias = "max-minor")]
    pub max_medium: Option<usize>,

    /// Quality Gate: maximum allowed LOW (Info) issues
    #[arg(long = "max-low", alias = "max-info")]
    pub max_low: Option<usize>,

    /// Quality Gate: maximum total findings allowed across scan
    #[arg(long = "max-total")]
    pub max_total: Option<usize>,

    /// Quality Gate: fail if ANY single rule fires more than this count
    #[arg(long = "max-per-rule")]
    pub max_per_rule: Option<usize>,

    /// Quality Gate: explicit per-rule violation cap (`RULE_ID=N`, repeatable)
    #[arg(long = "max-rule")]
    pub max_rule: Vec<String>,

    /// SLO Quality Gate: minimum acceptable Eco-Health Score (0..100)
    #[arg(long = "min-score")]
    pub min_score: Option<f64>,

    /// Monthly requests in the modeled application boundary
    #[arg(long = "requests")]
    pub monthly_requests: Option<f64>,
    /// SLO Quality Gate: maximum acceptable Carbon SCI (gCO2eq per 1,000 requests)
    #[arg(long = "max-sci")]
    pub max_sci: Option<f64>,

    /// Quality Gate: fail if Eco-Score drops or new findings appear vs SQLite history / --baseline
    #[arg(long = "fail-on-regression")]
    pub fail_on_regression: bool,

    /// Path to a saved `.ecoscan-baseline.json` snapshot to compare against
    #[arg(long = "baseline")]
    pub baseline: Option<PathBuf>,

    /// Save current scan's fingerprint snapshot as a baseline JSON file
    #[arg(long = "save-baseline")]
    pub save_baseline: Option<PathBuf>,

    /// Number of parallel worker threads (defaults to CPU cores)
    #[arg(short = 'j', long = "threads")]
    pub threads: Option<usize>,

    /// Read a local time-resolved inventory from measure --save. Use terminal or JSON output
    #[arg(long,conflicts_with_all=["watch","profile","instance","grid_json","grid_intensity","monthly_requests","metadata_preview"])]
    pub measurement: Option<PathBuf>,
    /// Ask for a window inventory, or expand a selected annual --profile scenario
    #[arg(long = "carbon")]
    pub carbon: bool,

    /// Deployment/cloud profile for carbon estimation (onprem, aws-us-east-1, aws-eu-west-3, aws-eu-north-1, aws-ap-south-1, gcp-europe-north1, azure-eastus)
    #[arg(long = "profile")]
    pub profile: Option<String>,

    /// Optional cloud VM SKU for --carbon modeling & Graviton comparison (e.g. m6i.xlarge, m7g.xlarge, c6i.large)
    #[arg(long = "instance")]
    pub instance: Option<String>,

    /// Explicit grid carbon intensity override (gCO2eq/kWh)
    #[arg(long = "grid-intensity")]
    pub grid_intensity: Option<f64>,

    /// Load grid carbon intensity from an Electricity Maps JSON snapshot file
    #[arg(long = "grid-json")]
    pub grid_json: Option<PathBuf>,

    /// Limit findings table rows displayed in terminal output (summary and score cover all issues)
    #[arg(long = "top")]
    pub top: Option<usize>,

    /// Push OpenTelemetry OTLP/HTTP JSON metrics after scan completion (e.g. http://localhost:4318/v1/metrics)
    #[arg(long = "otlp")]
    pub otlp: Option<String>,

    /// Custom HTTP headers for --otlp export (`KEY=VALUE`, repeatable)
    #[arg(long = "otlp-header")]
    pub otlp_headers: Vec<String>,

    /// Exit non-zero if pushing metrics to --otlp fails
    #[arg(long = "otlp-strict")]
    pub otlp_strict: bool,

    /// Upload scan telemetry to Ecoscan Enterprise API (`POST /api/v1/scans`, or set ECOSCAN_API_URL)
    #[arg(long = "api-url")]
    pub api_url: Option<String>,

    /// Bearer JWT or X-Ecoscan-Api-Key for --api-url uploads (or set ECOSCAN_API_TOKEN)
    #[arg(long = "api-token")]
    pub api_token: Option<String>,

    /// Path to Self-Certified Root CA PEM for TLS 1.3 verification with --api-url
    #[arg(long = "api-ca-cert")]
    pub api_ca_cert: Option<PathBuf>,

    /// Write the exact metadata envelope locally for inspection.
    #[arg(long = "metadata-out")]
    pub metadata_out: Option<PathBuf>,

    /// Exit non-zero if uploading scan results to --api-url fails
    #[arg(long = "api-strict")]
    pub api_strict: bool,

    /// Continuously watch files for changes and re-scan interactively
    #[arg(long = "watch")]
    pub watch: bool,

    /// Poll interval in milliseconds when using --watch
    #[arg(long = "interval-ms", default_value_t = 1200)]
    pub interval_ms: u64,

    /// Bypass incremental SHA-256 file scan cache and re-analyze all files from scratch
    #[arg(long = "no-cache")]
    pub no_cache: bool,
}

#[derive(Debug, Clone, Args)]
pub struct EstimateArgs {
    /// File or directory path to analyze
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Environment preset (onprem, aws-us-east-1, aws-eu-west-3, aws-eu-north-1, aws-ap-south-1, gcp-europe-north1, azure-eastus)
    #[arg(short = 'p', long = "profile")]
    pub profile: Option<String>,

    /// Optional cloud VM SKU (triggers CCF/Boavizta hardware profile & ARM Graviton comparison)
    #[arg(long = "instance")]
    pub instance: Option<String>,

    /// Load grid carbon intensity from an Electricity Maps JSON snapshot file
    #[arg(long = "grid-json")]
    pub grid_json: Option<PathBuf>,

    /// Average CPU utilization percentage (0..100)
    #[arg(long = "cpu-util")]
    pub cpu_util: Option<f64>,

    /// Server idle power at 0% CPU load in Watts (minWatts)
    #[arg(long = "min-watts")]
    pub min_watts: Option<f64>,

    /// Server peak power at 100% CPU load in Watts (maxWatts)
    #[arg(long = "max-watts")]
    pub max_watts: Option<f64>,

    /// Allocated memory in GB (CCF 0.392 W/GB model)
    #[arg(long = "ram-gb")]
    pub ram_gb: Option<f64>,

    /// Facility Power Usage Effectiveness (e.g. 1.52 on-prem avg, 1.14 AWS, 1.09 GCP)
    #[arg(long = "pue")]
    pub pue: Option<f64>,

    /// Grid carbon intensity in gCO2eq/kWh
    #[arg(long = "carbon-intensity")]
    pub carbon_intensity: Option<f64>,

    /// CPU frequency scale ratio for DVFS comparison (e.g. 1.0 nominal, 0.75 capped)
    #[arg(long = "freq-ratio")]
    pub freq_ratio: Option<f64>,

    /// I/O wait fraction (0.0..0.95), retained as metadata only
    #[arg(long = "io-bound")]
    pub io_bound: Option<f64>,

    /// Monthly functional units / requests for ISO 21031 SCI calculation
    #[arg(long = "requests")]
    pub monthly_requests: Option<f64>,

    /// Monthly network/web data egress in GB (SWDM v4 network segment only)
    #[arg(long = "payload-gb")]
    pub monthly_payload_gb: Option<f64>,

    /// Output format (terminal or json)
    #[arg(short = 'f', long = "format", default_value = "terminal")]
    pub format: String,
}

#[derive(Debug, Clone, Args)]
pub struct FixArgs {
    /// File or directory path to remediate (defaults to '.')
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Preview fixes without writing modified files
    #[arg(long = "dry-run")]
    pub dry_run: bool,

    /// Fix only git-staged files
    #[arg(long = "staged")]
    pub staged: bool,

    /// Fix only modified git working-tree files
    #[arg(long = "changed")]
    pub changed: bool,

    /// Fix only files changed since git ref
    #[arg(long = "since")]
    pub since: Option<String>,

    /// Filter target languages
    #[arg(short = 'l', long = "lang", value_delimiter = ',')]
    pub languages: Vec<String>,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CompletionShell {
    Bash,
    Zsh,
    Fish,
    PowerShell,
    Elvish,
}

#[derive(Debug, Clone, Args)]
pub struct CompletionsArgs {
    /// Shell dialect to output tab completions for
    #[arg(value_enum)]
    pub shell: CompletionShell,
}

#[derive(Debug, Clone, Args)]
pub struct AuditArgs {
    /// Target directory containing package.json / lockfiles / Cargo.toml / requirements.txt
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Grid carbon intensity (gCO2eq/kWh) used for SWDM v4 transfer emissions
    #[arg(long = "carbon-intensity")]
    pub carbon_intensity: Option<f64>,

    /// Fail (exit 1) if estimated JS bundle footprint exceeds threshold (kB)
    #[arg(long = "max-bundle-kb")]
    pub max_bundle_kb: Option<f64>,

    /// Fail (exit 1) if lockfile duplicate package count exceeds threshold
    #[arg(long = "max-dupes")]
    pub max_dupes: Option<usize>,

    /// Output format (terminal or json)
    #[arg(short = 'f', long = "format", default_value = "terminal")]
    pub format: String,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum TelemetrySourceArg {
    Kepler,
    Scaphandre,
    Codecarbon,
    Powerjoular,
}

#[derive(Debug, Clone, Args)]
pub struct CorrelateArgs {
    /// Hardware telemetry source format
    #[arg(long = "source", value_enum)]
    pub source: TelemetrySourceArg,

    /// Path to Prometheus exposition file (Kepler/Scaphandre/PowerJoular) or CodeCarbon emissions.csv
    #[arg(long = "file")]
    pub file: PathBuf,

    /// Associate imported samples with an existing scan ID in SQLite
    #[arg(long = "scan-id")]
    pub scan_id: Option<i64>,

    /// Summarize imported power and energy observations, without inferring CPU load
    #[arg(long = "calibrate")]
    pub calibrate: bool,

    /// Output format (terminal or json)
    #[arg(short = 'f', long = "format", default_value = "terminal")]
    pub format: String,
}

#[derive(Debug, Clone, Args)]
pub struct ExportArgs {
    /// Filter by project path or name substring
    #[arg(short = 'p', long = "project")]
    pub project: Option<String>,

    /// Maximum scans included in export payload
    #[arg(short = 'n', long = "limit", default_value_t = 200)]
    pub limit: usize,

    /// Output format (json or otlp)
    #[arg(short = 'f', long = "format", default_value = "json")]
    pub format: String,

    /// Push exported OpenTelemetry OTLP metrics directly to an OTLP/HTTP collector endpoint
    #[arg(long = "otlp")]
    pub otlp: Option<String>,

    /// Custom HTTP headers for --otlp push (`KEY=VALUE`, repeatable)
    #[arg(long = "otlp-header")]
    pub otlp_headers: Vec<String>,

    /// Optional output file path (prints to stdout if omitted)
    #[arg(short = 'o', long = "out")]
    pub out: Option<PathBuf>,
}

#[derive(Debug, Clone, Args)]
pub struct ServeArgs {
    /// Bind address host (defaults to 127.0.0.1)
    #[arg(long = "host", default_value = "127.0.0.1")]
    pub host: String,

    /// HTTP port to listen on
    #[arg(short = 'p', long = "port", default_value_t = 8787)]
    pub port: u16,

    /// Optional project filter for initial dashboard view
    #[arg(long = "project")]
    pub project: Option<String>,
}

#[derive(Debug, Clone, Args)]
pub struct HistoryArgs {
    /// Filter history by project path or project name substring
    #[arg(short = 'p', long = "project")]
    pub project: Option<String>,

    /// Maximum number of scans to display
    #[arg(short = 'n', long = "limit", default_value_t = 20)]
    pub limit: usize,

    /// Replay a stored scan ID or UUID prefix in full detail (supports --html and -f)
    #[arg(long = "show")]
    pub show: Option<String>,

    /// Clear recorded scans (combine with --keep, --project, or --prune)
    #[arg(long = "clear", alias = "clear-history")]
    pub clear: bool,

    /// Prune stale/orphaned records, stale file cache entries, and VACUUM SQLite
    #[arg(long = "prune")]
    pub prune: bool,

    /// Retain only scans newer than N days when pruning with --prune
    #[arg(long = "older-than-days")]
    pub older_than_days: Option<u64>,

    /// Retain the N most recent scans when clearing with --clear or pruning with --prune
    #[arg(long = "keep")]
    pub keep: Option<usize>,

    /// Clear incremental SHA-256 file scan cache entries in SQLite
    #[arg(long = "clear-cache")]
    pub clear_cache: bool,

    /// Output format (terminal, json, detailed, compact, sarif, markdown)
    #[arg(short = 'f', long = "format", value_enum, default_value_t = OutputFormat::Terminal)]
    pub format: OutputFormat,
}

#[derive(Debug, Clone, Args)]
pub struct StatsArgs {
    /// Filter analytics by project path or project name substring
    #[arg(short = 'p', long = "project")]
    pub project: Option<String>,

    /// Analyze up to the last N scans
    #[arg(short = 'n', long = "last", default_value_t = 50)]
    pub last: usize,

    /// Output format (terminal or json)
    #[arg(short = 'f', long = "format", default_value = "terminal")]
    pub format: String,
}

#[derive(Debug, Clone, Args)]
pub struct DiffArgs {
    /// Baseline scan ID or UUID prefix (if omitted alongside head, compares previous vs latest)
    pub base: Option<String>,

    /// Target scan ID or UUID prefix to compare against base
    pub head: Option<String>,

    /// Scope automatic last-two comparison to a specific project path or name
    #[arg(short = 'p', long = "project")]
    pub project: Option<String>,

    /// Output format (terminal or json)
    #[arg(short = 'f', long = "format", default_value = "terminal")]
    pub format: String,
}

#[derive(Debug, Clone, Args)]
pub struct RulesArgs {
    #[command(subcommand)]
    pub action: Option<RuleAction>,
    /// Filter by language (e.g. java, python, js, sql, dockerfile, rust)
    #[arg(short = 'l', long = "lang")]
    pub language: Option<String>,

    /// Filter by status (approved, in-progress, open-pr, deprecated)
    #[arg(short = 's', long = "status")]
    pub status: Option<String>,

    /// Filter by source framework (creedengo, cast, gsf, rgesn, gwf, gmt, aws-sus)
    #[arg(long = "source")]
    pub source: Option<String>,

    /// Filter by tag (e.g. sql, ai, android, web, cloud, containers)
    #[arg(short = 't', long = "tag")]
    pub tag: Option<String>,

    /// Output format (terminal or json)
    #[arg(short = 'f', long = "format", default_value = "terminal")]
    pub format: String,
}

#[derive(Debug, Clone, Args)]
pub struct ExplainArgs {
    /// Rule ID to explain (e.g. GCI72, CAST-06, GSF-01, RGESN-9.6, GMT-01)
    pub rule_id: String,
}

#[derive(Debug, Clone, Args)]
pub struct InitArgs {
    /// Directory where .ecoscan.toml will be created
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Overwrite existing .ecoscan.toml if present
    #[arg(long = "force")]
    pub force: bool,
}

#[derive(Debug, Clone, Args)]
pub struct CacheArgs {
    #[command(subcommand)]
    pub action: CacheAction,
}

#[derive(Debug, Clone, Subcommand)]
pub enum CacheAction {
    /// Show incremental SHA-256 cache entries, disk usage, and per-project counts
    Stats(CacheStatsArgs),
    /// Remove cache entries for deleted files or older than --older-than-days
    Prune(CachePruneArgs),
    /// Clear all cached file entries (globally or for --project)
    Clear(CacheClearArgs),
}

#[derive(Debug, Clone, Args)]
pub struct CacheStatsArgs {
    /// Filter cache stats by project path or name
    #[arg(short = 'p', long = "project")]
    pub project: Option<String>,

    /// Output format (terminal or json)
    #[arg(short = 'f', long = "format", default_value = "terminal")]
    pub format: String,
}

#[derive(Debug, Clone, Args)]
pub struct CachePruneArgs {
    /// Filter cache pruning by project path or name
    #[arg(short = 'p', long = "project")]
    pub project: Option<String>,

    /// Remove cached entries not touched in at least N days
    #[arg(long = "older-than-days")]
    pub older_than_days: Option<u64>,

    /// Remove cached entries whose source files no longer exist on disk
    #[arg(long = "missing")]
    pub missing: bool,

    /// Output format (terminal or json)
    #[arg(short = 'f', long = "format", default_value = "terminal")]
    pub format: String,
}

#[derive(Debug, Clone, Args)]
pub struct CacheClearArgs {
    /// Filter cache clearing by project path or name
    #[arg(short = 'p', long = "project")]
    pub project: Option<String>,

    /// Output format (terminal or json)
    #[arg(short = 'f', long = "format", default_value = "terminal")]
    pub format: String,
}

#[derive(Debug, Clone, Args)]
pub struct BenchArgs {
    /// Number of measured iterations
    #[arg(short = 'n', long = "iterations", default_value_t = 3)]
    pub iterations: usize,

    /// Number of unmeasured warmup runs before timing
    #[arg(short = 'w', long = "warmup", default_value_t = 1)]
    pub warmup: usize,

    /// Deployment profile preset for power modeling (onprem, aws-us-east-1, aws-eu-north-1, gcp-europe-north1, azure-eastus)
    #[arg(long = "profile")]
    pub profile: String,

    /// Cloud instance SKU override (e.g. m6i.xlarge, m7g.xlarge, c7g.large)
    #[arg(long = "instance")]
    pub instance: Option<String>,

    /// Custom grid carbon intensity (gCO2eq/kWh)
    #[arg(long = "grid-intensity")]
    pub grid_intensity: Option<f64>,

    /// Path to Electricity Maps JSON snapshot
    #[arg(long = "grid-json")]
    pub grid_json: Option<PathBuf>,

    /// Explicitly compare against the latest stored run for the same command in SQLite
    #[arg(long = "compare-last")]
    pub compare_last: bool,

    /// Output format (terminal or json)
    #[arg(short = 'f', long = "format", default_value = "terminal")]
    pub format: String,

    /// Command and arguments to benchmark (pass after `--`)
    #[arg(last = true, required = true)]
    pub command: Vec<String>,
}

#[derive(Debug, Clone, Args)]
pub struct CompareArgs {
    /// Baseline preset profile (required)
    pub from_profile: Option<String>,

    /// Target preset profile (omit only when varying the same profile)
    pub to_profile: Option<String>,

    /// Baseline cloud instance SKU (e.g. m6i.xlarge)
    #[arg(long = "from-instance")]
    pub from_instance: Option<String>,

    /// Target cloud instance SKU (e.g. m7g.xlarge)
    #[arg(long = "to-instance")]
    pub to_instance: Option<String>,

    /// Baseline language label only. Use workload for energy comparisons (e.g. python)
    #[arg(long = "from-lang")]
    pub from_lang: Option<String>,

    /// Target language label only. Use workload for energy comparisons (e.g. rust)
    #[arg(long = "to-lang")]
    pub to_lang: Option<String>,

    /// Override baseline grid carbon intensity (gCO2eq/kWh)
    #[arg(long = "from-grid")]
    pub from_grid: Option<f64>,

    /// Override target grid carbon intensity (gCO2eq/kWh)
    #[arg(long = "to-grid")]
    pub to_grid: Option<f64>,

    /// Override baseline facility PUE
    #[arg(long = "from-pue")]
    pub from_pue: Option<f64>,

    /// Override target facility PUE
    #[arg(long = "to-pue")]
    pub to_pue: Option<f64>,

    /// Average active CPU utilization percentage across both scenarios
    #[arg(long = "cpu-util")]
    pub cpu_util: Option<f64>,

    /// Monthly requests/functional units for ISO 21031 SCI
    #[arg(long = "monthly-requests")]
    pub monthly_requests: Option<f64>,

    /// Monthly network egress GB for SWDM v4
    #[arg(long = "monthly-payload-gb")]
    pub monthly_payload_gb: Option<f64>,

    /// Output format (terminal or json)
    #[arg(short = 'f', long = "format", default_value = "terminal")]
    pub format: String,
}

#[derive(Debug, Clone, Args)]
pub struct SuppressArgs {
    /// Source file (inline suppression) or directory/.ecoscan.toml (with --config)
    #[arg(default_value = ".")]
    pub target: PathBuf,

    /// 1-based line number in target source file for inline `ecoscan-ignore` comment
    #[arg(short = 'l', long = "line")]
    pub line: Option<usize>,

    /// Rule ID to suppress (also honors global `-r` / `--rule`)
    #[arg(long = "rule-id")]
    pub rule_id: Option<String>,

    /// Path or glob pattern to add to `.ecoscan.toml` (with --config; also honors global `-i`)
    #[arg(long = "pattern")]
    pub patterns: Vec<String>,

    /// Optional rationale appended to inline suppression comment
    #[arg(long = "reason")]
    pub reason: Option<String>,

    /// Update `.ecoscan.toml` top-level `ignore = [...]` instead of inserting an inline comment
    #[arg(long = "config")]
    pub config: bool,

    /// Preview suppression without modifying files on disk
    #[arg(long = "dry-run")]
    pub dry_run: bool,

    /// Output format (terminal or json)
    #[arg(short = 'f', long = "format", default_value = "terminal")]
    pub format: String,
}

#[derive(Debug, Clone, Args)]
pub struct UpgradeArgs {
    /// Optional target version or tag (e.g. 0.2.0 or v0.2.0; defaults to latest release)
    pub target: Option<String>,

    /// Explicit target version tag alias (`--tag 0.2.0` or `--to 0.2.0`)
    #[arg(short = 't', long = "tag", alias = "to")]
    pub tag: Option<String>,

    /// GitHub `owner/repo` slug used to download official release archives
    #[arg(long = "repo")]
    pub repo: Option<String>,

    /// Override base download URL for release assets (skips GitHub Releases API lookup)
    #[arg(long = "release-url")]
    pub release_url: Option<String>,

    /// Install/upgrade from a local `.tar.gz`, `.zip`, or executable binary (offline mode)
    #[arg(long = "archive")]
    pub archive: Option<PathBuf>,

    /// Explicit `.sha256` checksum file matching `--archive`
    #[arg(long = "checksum")]
    pub checksum: Option<PathBuf>,

    /// Destination binary path (defaults to current running `ecoscan` executable)
    #[arg(long = "install-path")]
    pub install_path: Option<PathBuf>,

    /// Check available version without replacing the executable
    #[arg(long = "check")]
    pub check: bool,

    /// Reinstall even if current version already matches target version
    #[arg(short = 'y', long = "yes", alias = "force")]
    pub yes: bool,

    /// Output format (terminal or json)
    #[arg(short = 'f', long = "format", default_value = "terminal")]
    pub format: String,
}

#[derive(Debug, Clone, Subcommand)]
pub enum RuleAction {
    /// Show proposed input sizes and observed paired ranges per rule and language (JSON)
    Ranges {
        /// Optional rule ID, defaults to all entries
        rule_id: Option<String>,
        /// JSON study containing repeated baseline and candidate samples per unit
        #[arg(long)]
        samples: Option<PathBuf>,
    },
    Verify,
    Coverage,
    Explain(ExplainArgs),
}

#[derive(Debug, Subcommand)]
pub enum PublishAction {
    Pending,
    Retry {
        #[arg(long)]
        api_url: Option<String>,
        #[arg(long)]
        api_ca_cert: Option<PathBuf>,
    },
}
