//! Persistent SQLite storage for Ecoscan scan history, diffs, and longitudinal stats.

use crate::cache::{CachedFileEntry, ScanCacheBackend};
use crate::carbon::CarbonEstimateReport;
use crate::model::{Issue, OrgMetadata, ProjectProfile, QualityGateResult, ScanReport, Severity};
use crate::telemetry::{DashboardExportPayload, TelemetrySample};
use anyhow::{Context, Result};
use rusqlite::{params, params_from_iter, types::Value, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const SCHEMA_VERSION: i32 = 8;

/// Captured filter & rule configuration serialized alongside each stored scan.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FilterSnapshot {
    #[serde(default)]
    pub digest: Option<String>,
    pub languages: Vec<String>,
    pub statuses: Vec<String>,
    pub sources: Vec<String>,
    pub min_severity: String,
    pub include_rules: Vec<String>,
    pub exclude_rules: Vec<String>,
    pub ignore_patterns: Vec<String>,
    pub custom_rule_ids: Vec<String>,
    pub include_deprecated: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GitContext {
    pub branch: Option<String>,
    pub commit: Option<String>,
    pub dirty: bool,
    pub remote: Option<String>,
}

/// Summary row for a single historical scan stored in SQLite.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanSummaryRow {
    pub id: i64,
    pub scan_uuid: String,
    pub project_id: i64,
    pub project_name: String,
    pub canonical_root: String,
    pub ecoscan_version: String,
    pub started_at: String,
    pub started_at_unix: i64,
    pub target_path: String,
    pub duration_ms: u64,
    pub files_scanned: usize,
    pub lines_scanned: usize,
    pub total_issues: usize,
    pub critical_count: usize,
    pub major_count: usize,
    pub minor_count: usize,
    pub info_count: usize,
    pub remediation_minutes: u32,
    pub eco_score: f64,
    pub eco_grade: String,
    pub score_delta: Option<f64>,
    pub git_branch: Option<String>,
    pub git_commit: Option<String>,
    pub git_dirty: bool,
    pub cloud_profile: Option<String>,
    pub est_kwh_year: Option<f64>,
    pub est_co2_kg_year: Option<f64>,
    pub est_savings_kg_year: Option<f64>,
    #[serde(default)]
    pub est_savings_kwh_year: Option<f64>,
    pub sci_g_per_1k_req: Option<f64>,
    pub org_name: Option<String>,
    pub team_name: Option<String>,
    pub service_name: Option<String>,
    pub environment: Option<String>,
    pub repo_topology: Option<String>,
    pub project_type: Option<String>,
    pub quality_gate_passed: Option<bool>,
}

/// Delta metrics computed immediately when recording a scan vs the project's prior scan.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ScanDeltaSummary {
    pub previous_scan_id: i64,
    pub previous_started_at: String,
    pub previous_eco_score: f64,
    pub previous_eco_grade: String,
    pub previous_total_issues: usize,
    pub previous_est_kwh_year: Option<f64>,
    pub previous_est_co2_kg_year: Option<f64>,
    pub previous_est_savings_kwh_year: Option<f64>,
    pub previous_est_savings_kg_year: Option<f64>,
    pub previous_git_commit: Option<String>,
    pub score_delta: f64,
    pub issues_delta: isize,
    pub kwh_delta: Option<f64>,
    pub co2_delta: Option<f64>,
    pub savings_kwh_delta: Option<f64>,
    pub new_findings: usize,
    pub resolved_findings: usize,
    pub persistent_findings: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordedScanOutcome {
    pub scan_id: i64,
    pub scan_uuid: String,
    #[serde(default)]
    pub current_started_at: String,
    pub project_name: String,
    pub db_path: PathBuf,
    pub delta: Option<ScanDeltaSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamedStat {
    pub name: String,
    pub count: usize,
    pub remediation_minutes: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleAggregateStat {
    pub rule_id: String,
    pub rule_name: String,
    pub source_framework: String,
    pub total_hits: usize,
    pub scans_affected: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileHotspotStat {
    pub file_path: String,
    pub language: String,
    pub total_hits: usize,
    pub latest_hits: usize,
    pub remediation_minutes: u32,
}

/// Longitudinal sustainability statistics aggregated from SQLite scan history.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryStats {
    pub total_scans: usize,
    pub projects_tracked: usize,
    pub earliest_score: Option<f64>,
    pub latest_score: Option<f64>,
    pub best_score: Option<f64>,
    pub worst_score: Option<f64>,
    pub average_score: Option<f64>,
    pub score_trend: Vec<f64>,
    pub total_issues_latest: usize,
    pub issues_delta_since_first: isize,
    pub total_remediation_minutes_latest: u32,
    pub top_rules: Vec<RuleAggregateStat>,
    pub top_files: Vec<FileHotspotStat>,
    pub by_framework: Vec<NamedStat>,
    pub by_category: Vec<NamedStat>,
    pub by_language: Vec<NamedStat>,
    pub recent_scans: Vec<ScanSummaryRow>,
}

/// Stored finding item used inside scan diffs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffFinding {
    pub fingerprint: String,
    pub rule_id: String,
    pub rule_name: String,
    pub source_framework: String,
    pub severity: String,
    pub file_path: String,
    pub row_num: usize,
    pub col_num: usize,
    pub message: String,
    pub suggested_fix: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanDiff {
    pub base_scan: ScanSummaryRow,
    pub head_scan: ScanSummaryRow,
    pub score_delta: f64,
    pub files_delta: isize,
    pub remediation_delta: i64,
    pub persistent_count: usize,
    pub new_findings: Vec<DiffFinding>,
    pub resolved_findings: Vec<DiffFinding>,
}

/// Per-project breakdown of cached per-file SHA-256 scan entries.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheProjectSummary {
    pub canonical_root: String,
    pub entries: usize,
    pub cached_lines: usize,
    pub payload_bytes: usize,
    pub last_updated_unix: i64,
}

/// Overview of SQLite incremental file cache & persisted table counts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheStatsReport {
    pub db_path: String,
    pub db_size_bytes: u64,
    pub total_entries: usize,
    pub distinct_projects: usize,
    pub total_cached_lines: usize,
    pub total_payload_bytes: usize,
    pub total_scans_stored: usize,
    pub total_benchmark_runs: usize,
    pub oldest_entry_unix: Option<i64>,
    pub newest_entry_unix: Option<i64>,
    pub projects: Vec<CacheProjectSummary>,
}

/// Counts of entries removed during `ecoscan cache prune`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachePruneReport {
    pub removed_entries: usize,
    pub removed_expired: usize,
    pub removed_missing_files: usize,
    pub remaining_entries: usize,
}

/// Counts of records pruned during `ecoscan history --prune`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryPruneReport {
    pub deleted_scans: usize,
    pub deleted_orphaned_projects: usize,
    pub deleted_orphaned_telemetry: usize,
    pub pruned_cache_entries: usize,
    pub vacuum_reclaimed_bytes: i64,
}

/// Persisted execution metrics for `ecoscan bench`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkRunRecord {
    pub git_commit: Option<String>,
    pub id: i64,
    pub command_line: String,
    pub command_hash: String,
    pub working_dir: String,
    pub executed_at: String,
    pub executed_at_unix: i64,
    pub iterations: usize,
    pub warmup_runs: usize,
    pub exit_code: i32,
    pub wall_ms_mean: f64,
    pub wall_ms_min: f64,
    pub wall_ms_max: f64,
    pub cpu_time_ms_mean: f64,
    pub avg_cpu_percent: f64,
    pub peak_rss_kb: u64,
    pub est_energy_mwh: f64,
    pub est_co2_mg: f64,
    pub cloud_profile: String,
    pub grid_intensity: f64,
}

/// SQLite-backed persistence handle for Ecoscan scan history and analytics.
pub struct HistoryStore {
    conn: Connection,
    path: PathBuf,
}

/// Resolves the default SQLite DB path (`$ECOSCAN_DB`, `$XDG_DATA_HOME/ecoscan/history.db`, or `~/.ecoscan/history.db`).
pub fn default_db_path() -> PathBuf {
    if let Ok(env_path) = std::env::var("ECOSCAN_DB") {
        let trimmed = env_path.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        let trimmed = xdg.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("ecoscan").join("history.db");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join(".ecoscan").join("history.db");
        }
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let trimmed = profile.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join(".ecoscan").join("history.db");
        }
    }
    PathBuf::from(".ecoscan").join("history.db")
}

impl HistoryStore {
    /// Opens (or initializes) a SQLite history database at `path`.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).with_context(|| {
                    format!("Failed to create SQLite DB directory {}", parent.display())
                })?;
            }
        }
        let conn = Connection::open(path)
            .with_context(|| format!("Failed to open SQLite database {}", path.display()))?;
        let mut store = Self {
            conn,
            path: path.to_path_buf(),
        };
        store.configure_connection(true)?;
        store.migrate()?;
        Ok(store)
    }

    /// Opens an isolated in-memory SQLite database (primarily for tests).
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let mut store = Self {
            conn,
            path: PathBuf::from(":memory:"),
        };
        store.configure_connection(false)?;
        store.migrate()?;
        Ok(store)
    }

    pub fn db_path(&self) -> &Path {
        &self.path
    }

    fn configure_connection(&self, enable_wal: bool) -> Result<()> {
        self.conn.pragma_update(None, "foreign_keys", "ON")?;
        self.conn.busy_timeout(std::time::Duration::from_secs(5))?;
        if enable_wal {
            let _: String = self
                .conn
                .query_row("PRAGMA journal_mode = WAL;", [], |r| r.get(0))
                .unwrap_or_else(|_| "delete".to_string());
            self.conn.pragma_update(None, "synchronous", "NORMAL")?;
        }
        Ok(())
    }

    fn migrate(&mut self) -> Result<()> {
        let current_ver: i32 = self
            .conn
            .query_row("PRAGMA user_version;", [], |r| r.get(0))?;
        if current_ver >= SCHEMA_VERSION {
            return Ok(());
        }

        let (now_iso, _) = utc_now_iso_and_unix();
        let tx = self.conn.transaction()?;
        tx.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS schema_migrations (
                version     INTEGER PRIMARY KEY,
                applied_at  TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS projects (
                id             INTEGER PRIMARY KEY AUTOINCREMENT,
                canonical_root TEXT NOT NULL UNIQUE,
                name           TEXT NOT NULL,
                git_remote     TEXT,
                first_seen_at  TEXT NOT NULL,
                last_seen_at   TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS scans (
                id                    INTEGER PRIMARY KEY AUTOINCREMENT,
                scan_uuid             TEXT NOT NULL UNIQUE,
                project_id            INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                ecoscan_version       TEXT NOT NULL,
                started_at            TEXT NOT NULL,
                started_at_unix       INTEGER NOT NULL,
                target_path           TEXT NOT NULL,
                duration_ms           INTEGER NOT NULL,
                files_scanned         INTEGER NOT NULL,
                lines_scanned         INTEGER NOT NULL,
                total_issues          INTEGER NOT NULL,
                critical_count        INTEGER NOT NULL,
                major_count           INTEGER NOT NULL,
                minor_count           INTEGER NOT NULL,
                info_count            INTEGER NOT NULL,
                remediation_minutes   INTEGER NOT NULL,
                eco_score             REAL NOT NULL,
                eco_grade             TEXT NOT NULL,
                git_branch            TEXT,
                git_commit            TEXT,
                git_dirty             INTEGER NOT NULL DEFAULT 0,
                filter_snapshot_json  TEXT NOT NULL,
                host_os               TEXT NOT NULL,
                host_arch             TEXT NOT NULL,
                cloud_profile         TEXT,
                est_kwh_year          REAL,
                est_co2_kg_year       REAL,
                est_savings_kg_year   REAL,
                est_savings_kwh_year  REAL,
                sci_g_per_1k_req      REAL,
                org_name              TEXT,
                team_name             TEXT,
                service_name          TEXT,
                environment           TEXT,
                repo_topology         TEXT,
                project_type          TEXT,
                build_systems_json    TEXT,
                frameworks_json       TEXT,
                languages_json        TEXT,
                quality_gate_passed   INTEGER
            );

            CREATE TABLE IF NOT EXISTS telemetry_samples (
                id                      INTEGER PRIMARY KEY AUTOINCREMENT,
                scan_id                 INTEGER REFERENCES scans(id) ON DELETE SET NULL,
                project_id              INTEGER REFERENCES projects(id) ON DELETE CASCADE,
                provider                TEXT NOT NULL,
                recorded_at             TEXT NOT NULL,
                node_or_host            TEXT NOT NULL,
                workload_name           TEXT,
                cpu_watts               REAL,
                ram_watts               REAL,
                gpu_watts               REAL,
                total_kwh               REAL,
                carbon_intensity_g_kwh  REAL,
                measured_co2_g          REAL,
                metadata_json           TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS scan_findings (
                id                   INTEGER PRIMARY KEY AUTOINCREMENT,
                scan_id              INTEGER NOT NULL REFERENCES scans(id) ON DELETE CASCADE,
                fingerprint          TEXT NOT NULL,
                rule_id              TEXT NOT NULL,
                reference_id         TEXT NOT NULL,
                rule_name            TEXT NOT NULL,
                source_framework     TEXT NOT NULL,
                issue_category       TEXT NOT NULL,
                rule_status          TEXT NOT NULL,
                severity             TEXT NOT NULL,
                language             TEXT NOT NULL,
                file_path            TEXT NOT NULL,
                row_num              INTEGER NOT NULL,
                col_num              INTEGER NOT NULL,
                end_col_num          INTEGER NOT NULL,
                message              TEXT NOT NULL,
                suggested_fix        TEXT NOT NULL,
                impact               TEXT NOT NULL,
                remediation_cost     TEXT NOT NULL,
                remediation_minutes  INTEGER NOT NULL,
                snippet              TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS scan_language_stats (
                scan_id              INTEGER NOT NULL REFERENCES scans(id) ON DELETE CASCADE,
                language             TEXT NOT NULL,
                issue_count          INTEGER NOT NULL,
                remediation_minutes  INTEGER NOT NULL,
                PRIMARY KEY (scan_id, language)
            );

            CREATE TABLE IF NOT EXISTS scan_framework_stats (
                scan_id              INTEGER NOT NULL REFERENCES scans(id) ON DELETE CASCADE,
                framework            TEXT NOT NULL,
                issue_count          INTEGER NOT NULL,
                remediation_minutes  INTEGER NOT NULL,
                PRIMARY KEY (scan_id, framework)
            );

            CREATE TABLE IF NOT EXISTS scan_category_stats (
                scan_id              INTEGER NOT NULL REFERENCES scans(id) ON DELETE CASCADE,
                category             TEXT NOT NULL,
                issue_count          INTEGER NOT NULL,
                remediation_minutes  INTEGER NOT NULL,
                PRIMARY KEY (scan_id, category)
            );

            CREATE TABLE IF NOT EXISTS scan_file_hotspots (
                scan_id              INTEGER NOT NULL REFERENCES scans(id) ON DELETE CASCADE,
                file_path            TEXT NOT NULL,
                language             TEXT NOT NULL,
                issue_count          INTEGER NOT NULL,
                critical_count       INTEGER NOT NULL,
                major_count          INTEGER NOT NULL,
                remediation_minutes  INTEGER NOT NULL,
                PRIMARY KEY (scan_id, file_path)
            );

            CREATE TABLE IF NOT EXISTS file_scan_cache (
                canonical_root          TEXT NOT NULL,
                rel_path                TEXT NOT NULL,
                filter_hash             TEXT NOT NULL,
                file_size               INTEGER NOT NULL,
                mtime_nanos             INTEGER NOT NULL,
                content_sha256          TEXT NOT NULL,
                lines_scanned           INTEGER NOT NULL,
                issues_json             TEXT NOT NULL,
                call_summary_json       TEXT NOT NULL,
                dead_code_summary_json  TEXT NOT NULL,
                updated_at_unix         INTEGER NOT NULL,
                PRIMARY KEY (canonical_root, rel_path, filter_hash)
            );

            CREATE INDEX IF NOT EXISTS idx_file_scan_cache_lookup
                ON file_scan_cache(canonical_root, filter_hash);

            CREATE TABLE IF NOT EXISTS component_scores (
              scan_id INTEGER NOT NULL REFERENCES scans(id) ON DELETE CASCADE,
              path TEXT NOT NULL, score REAL NOT NULL, PRIMARY KEY(scan_id,path)
            );
            CREATE TABLE IF NOT EXISTS benchmark_runs (
                id                      INTEGER PRIMARY KEY AUTOINCREMENT,
                command_line            TEXT NOT NULL,
                command_hash            TEXT NOT NULL,
                working_dir             TEXT NOT NULL,
                executed_at             TEXT NOT NULL,
                executed_at_unix        INTEGER NOT NULL,
                iterations              INTEGER NOT NULL,
                warmup_runs             INTEGER NOT NULL,
                exit_code               INTEGER NOT NULL,
                wall_ms_mean            REAL NOT NULL,
                wall_ms_min             REAL NOT NULL,
                wall_ms_max             REAL NOT NULL,
                cpu_time_ms_mean        REAL NOT NULL,
                avg_cpu_percent         REAL NOT NULL,
                peak_rss_kb             INTEGER NOT NULL,
                est_energy_mwh          REAL NOT NULL,
                est_co2_mg              REAL NOT NULL,
                cloud_profile           TEXT NOT NULL,
                grid_intensity          REAL NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_benchmark_cmd
                ON benchmark_runs(command_hash, executed_at_unix DESC, id DESC);

            CREATE INDEX IF NOT EXISTS idx_scans_project_time
                ON scans(project_id, started_at_unix DESC, id DESC);
            CREATE INDEX IF NOT EXISTS idx_scans_org_team
                ON scans(org_name, team_name, started_at_unix DESC);
            CREATE INDEX IF NOT EXISTS idx_telemetry_project_time
                ON telemetry_samples(project_id, recorded_at DESC);
            CREATE INDEX IF NOT EXISTS idx_findings_scan
                ON scan_findings(scan_id);
            CREATE INDEX IF NOT EXISTS idx_findings_rule
                ON scan_findings(rule_id);
            CREATE INDEX IF NOT EXISTS idx_findings_fingerprint
                ON scan_findings(fingerprint);
            CREATE INDEX IF NOT EXISTS idx_findings_file
                ON scan_findings(file_path);
            ",
        )?;
        if current_ver < 2 || current_ver < 4 {
            ensure_scans_carbon_columns(&tx)?;
        }
        if current_ver < 3 {
            ensure_v3_columns(&tx)?;
        }
        tx.execute(
            "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
            params![SCHEMA_VERSION, now_iso],
        )?;
        tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        ensure_columns(
            &tx,
            "scans",
            &[("carbon_snapshot", "TEXT"), ("measurement", "TEXT")],
        )?;
        ensure_columns(&tx, "benchmark_runs", &[("git_commit", "TEXT")])?;
        tx.commit()?;
        Ok(())
    }

    /// Computes delta vs latest scan in SQLite without inserting (for Quality Gate regression checks).
    pub fn preview_delta(&self, report: &ScanReport) -> Result<Option<ScanDeltaSummary>> {
        self.preview_scoped_delta(report, None)
    }
    pub fn preview_scoped_delta(
        &self,
        report: &ScanReport,
        digest: Option<&str>,
    ) -> Result<Option<ScanDeltaSummary>> {
        let canonical = resolve_canonical_root(&report.root);
        let canonical_str = canonical.display().to_string();
        let project_id: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM projects WHERE canonical_root = ?1 LIMIT 1",
                params![canonical_str],
                |r| r.get(0),
            )
            .optional()?;
        let Some(pid) = project_id else {
            return Ok(None);
        };
        let prepared: Vec<(String, String, &Issue)> = report
            .issues
            .iter()
            .map(|issue| {
                let rel = normalize_relative_path(&report.root, &canonical, &issue.file);
                let fp = finding_fingerprint(&issue.rule_id, &rel, &issue.snippet);
                (fp, rel, issue)
            })
            .collect();
        compute_prior_scan_delta(&self.conn, pid, report, &prepared, None, digest)
    }

    /// Atomically persists a completed `ScanReport`, project metadata, rollups, and fingerprinted findings.
    pub fn record_scan(
        &mut self,
        report: &ScanReport,
        filter: &FilterSnapshot,
    ) -> Result<RecordedScanOutcome> {
        self.record_scan_full(report, filter, None, None, None, None, None)
    }

    /// Atomically persists a completed `ScanReport` together with optional energy/SCI carbon estimates.
    pub fn record_scan_with_carbon(
        &mut self,
        report: &ScanReport,
        filter: &FilterSnapshot,
        carbon: Option<&CarbonEstimateReport>,
    ) -> Result<RecordedScanOutcome> {
        self.record_scan_full(report, filter, carbon, None, None, None, None)
    }

    /// Full enterprise persistence including project topology, org/team dimensions, and quality gate status.
    #[allow(clippy::too_many_arguments)]
    pub fn record_scan_full(
        &mut self,
        report: &ScanReport,
        filter: &FilterSnapshot,
        carbon: Option<&CarbonEstimateReport>,
        project: Option<&ProjectProfile>,
        org: Option<&OrgMetadata>,
        gate: Option<&QualityGateResult>,
        measurement: Option<&serde_json::Value>,
    ) -> Result<RecordedScanOutcome> {
        let canonical = resolve_canonical_root(&report.root);
        let canonical_str = canonical.display().to_string();
        let git_ctx = collect_git_context(&canonical);
        let project_name = derive_project_name(&canonical, git_ctx.remote.as_deref());
        let (now_iso, now_unix) = utc_now_iso_and_unix();
        let scan_uuid = uuid::Uuid::new_v4().to_string();
        let filter_json = serde_json::to_string(filter).unwrap_or_else(|_| "{}".to_string());

        let counts = SeverityCounts::from_issues(&report.issues);

        let prepared_findings: Vec<(String, String, &Issue)> = report
            .issues
            .iter()
            .map(|issue| {
                let rel = normalize_relative_path(&report.root, &canonical, &issue.file);
                let fp = finding_fingerprint(&issue.rule_id, &rel, &issue.snippet);
                (fp, rel, issue)
            })
            .collect();

        let tx = self.conn.transaction()?;

        // Upsert project
        tx.execute(
            "INSERT INTO projects (canonical_root, name, git_remote, first_seen_at, last_seen_at)
             VALUES (?1, ?2, ?3, ?4, ?4)
             ON CONFLICT(canonical_root) DO UPDATE SET
               name = excluded.name,
               git_remote = COALESCE(excluded.git_remote, projects.git_remote),
               last_seen_at = excluded.last_seen_at",
            params![canonical_str, project_name, git_ctx.remote, now_iso],
        )?;
        let project_id: i64 = tx.query_row(
            "SELECT id FROM projects WHERE canonical_root = ?1 LIMIT 1",
            params![canonical_str],
            |r| r.get(0),
        )?;

        // Check prior scan for delta calculation before inserting current scan
        let delta = compute_prior_scan_delta(
            &tx,
            project_id,
            report,
            &prepared_findings,
            carbon,
            filter.digest.as_deref(),
        )?;

        let build_systems_json = project
            .map(|p| serde_json::to_string(&p.build_systems).unwrap_or_else(|_| "[]".to_string()));
        let frameworks_json = project
            .map(|p| serde_json::to_string(&p.frameworks).unwrap_or_else(|_| "[]".to_string()));
        let languages_json = project
            .map(|p| serde_json::to_string(&p.languages).unwrap_or_else(|_| "[]".to_string()));
        let gate_flag: Option<i32> = gate.filter(|g| g.configured).map(|g| i32::from(g.passed));

        tx.execute(
            "INSERT INTO scans (
                scan_uuid, project_id, ecoscan_version, started_at, started_at_unix,
                target_path, duration_ms, files_scanned, lines_scanned, total_issues,
                critical_count, major_count, minor_count, info_count,
                remediation_minutes, eco_score, eco_grade,
                git_branch, git_commit, git_dirty, filter_snapshot_json, host_os, host_arch,
                cloud_profile, est_kwh_year, est_co2_kg_year, est_savings_kg_year, est_savings_kwh_year, sci_g_per_1k_req,
                org_name, team_name, service_name, environment,
                repo_topology, project_type, build_systems_json, frameworks_json, languages_json,
                quality_gate_passed
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5,
                ?6, ?7, ?8, ?9, ?10,
                ?11, ?12, ?13, ?14,
                ?15, ?16, ?17,
                ?18, ?19, ?20, ?21, ?22, ?23,
                ?24, ?25, ?26, ?27, ?28, ?29,
                ?30, ?31, ?32, ?33,
                ?34, ?35, ?36, ?37, ?38,
                ?39
            )",
            params![
                scan_uuid,
                project_id,
                report.version,
                now_iso,
                now_unix,
                report.root.display().to_string(),
                report.duration_ms as i64,
                report.files_scanned as i64,
                report.lines_scanned as i64,
                report.issues.len() as i64,
                counts.critical as i64,
                counts.major as i64,
                counts.minor as i64,
                counts.info as i64,
                report.total_remediation_minutes as i64,
                report.eco_score,
                report.eco_grade,
                git_ctx.branch,
                git_ctx.commit,
                i32::from(git_ctx.dirty),
                filter_json,
                std::env::consts::OS,
                std::env::consts::ARCH,
                carbon.map(|c| c.profile.profile_name.as_str()),
                carbon.map(|c| c.baseline_total_kwh_year),
                carbon.map(|c| c.baseline_total_co2_kg_year),
                carbon.map(|c| c.co2_saved_kg_year),
                carbon.map(|c| c.kwh_saved_year),
                carbon.map(|c| c.baseline_sci_g_per_1k_req),
                org.and_then(|o| o.org.as_deref()),
                org.and_then(|o| o.team.as_deref()),
                org.and_then(|o| o.service.as_deref()),
                org.and_then(|o| o.environment.as_deref()),
                project.map(|p| p.topology.slug()),
                project.map(|p| p.project_type.as_str()),
                build_systems_json.as_deref(),
                frameworks_json.as_deref(),
                languages_json.as_deref(),
                gate_flag,
            ],
        )?;
        let scan_id = tx.last_insert_rowid();
        if carbon.is_some() || measurement.is_some() {
            tx.execute(
                "UPDATE scans SET carbon_snapshot=?1,measurement=?2 WHERE id=?3",
                params![
                    carbon.map(serde_json::to_string).transpose()?,
                    measurement.map(serde_json::to_string).transpose()?,
                    scan_id
                ],
            )?;
        }
        if !report.coverage.components.is_empty() {
            tx.execute(
                "INSERT INTO component_scores(scan_id,path,score)
          SELECT ?1,json_extract(value,'$.path'),json_extract(value,'$.score') FROM json_each(?2)",
                params![scan_id, serde_json::to_string(&report.coverage.components)?],
            )?;
        }

        let mut lang_agg: HashMap<&str, (usize, u32)> = HashMap::new();
        let mut fw_agg: HashMap<&str, (usize, u32)> = HashMap::new();
        let mut cat_agg: HashMap<&str, (usize, u32)> = HashMap::new();
        let mut file_agg: HashMap<String, (&str, usize, usize, usize, u32)> = HashMap::new();
        let mut finding_rows: Vec<Vec<Value>> = Vec::with_capacity(prepared_findings.len());

        for (fp, rel_path, issue) in &prepared_findings {
            let fw = issue.source.short_label();
            let cat = issue.category.label();
            let lang = issue.language.display_name();

            finding_rows.push(vec![
                Value::Integer(scan_id),
                Value::Text(fp.clone()),
                Value::Text(issue.rule_id.clone()),
                Value::Text(issue.creedengo_id.clone()),
                Value::Text(issue.title.clone()),
                Value::Text(fw.to_string()),
                Value::Text(cat.to_string()),
                Value::Text(issue.status.label().to_string()),
                Value::Text(issue.severity.label().to_string()),
                Value::Text(lang.to_string()),
                Value::Text(rel_path.clone()),
                Value::Integer(issue.line as i64),
                Value::Integer(issue.column as i64),
                Value::Integer(issue.end_column as i64),
                Value::Text(issue.message.clone()),
                Value::Text(issue.recommendation.clone()),
                Value::Text(issue.impact.clone()),
                Value::Text(issue.remediation_cost.clone()),
                Value::Integer(issue.remediation_minutes as i64),
                Value::Text(issue.snippet.clone()),
            ]);

            let le = lang_agg.entry(lang).or_insert((0, 0));
            le.0 += 1;
            le.1 += issue.remediation_minutes;

            let fe = fw_agg.entry(fw).or_insert((0, 0));
            fe.0 += 1;
            fe.1 += issue.remediation_minutes;

            let ce = cat_agg.entry(cat).or_insert((0, 0));
            ce.0 += 1;
            ce.1 += issue.remediation_minutes;

            let fl = file_agg
                .entry(rel_path.clone())
                .or_insert((lang, 0, 0, 0, 0));
            fl.1 += 1;
            if issue.severity == Severity::Critical {
                fl.2 += 1;
            } else if issue.severity == Severity::Major {
                fl.3 += 1;
            }
            fl.4 += issue.remediation_minutes;
        }

        insert_batched_rows(
            &tx,
            "scan_findings",
            &[
                "scan_id",
                "fingerprint",
                "rule_id",
                "reference_id",
                "rule_name",
                "source_framework",
                "issue_category",
                "rule_status",
                "severity",
                "language",
                "file_path",
                "row_num",
                "col_num",
                "end_col_num",
                "message",
                "suggested_fix",
                "impact",
                "remediation_cost",
                "remediation_minutes",
                "snippet",
            ],
            finding_rows,
        )?;

        insert_dimension_stats(&tx, scan_id, "scan_language_stats", "language", &lang_agg)?;
        insert_dimension_stats(&tx, scan_id, "scan_framework_stats", "framework", &fw_agg)?;
        insert_dimension_stats(&tx, scan_id, "scan_category_stats", "category", &cat_agg)?;

        let hotspot_rows: Vec<Vec<Value>> = file_agg
            .into_iter()
            .map(|(fp, (lang, cnt, crit, maj, mins))| {
                vec![
                    Value::Integer(scan_id),
                    Value::Text(fp),
                    Value::Text(lang.to_string()),
                    Value::Integer(cnt as i64),
                    Value::Integer(crit as i64),
                    Value::Integer(maj as i64),
                    Value::Integer(mins as i64),
                ]
            })
            .collect();
        insert_batched_rows(
            &tx,
            "scan_file_hotspots",
            &[
                "scan_id",
                "file_path",
                "language",
                "issue_count",
                "critical_count",
                "major_count",
                "remediation_minutes",
            ],
            hotspot_rows,
        )?;

        tx.commit()?;

        Ok(RecordedScanOutcome {
            scan_id,
            scan_uuid,
            current_started_at: now_iso,
            project_name,
            db_path: self.path.clone(),
            delta,
        })
    }

    /// Lists recorded scans (newest first), optionally scoped to a project path or name substring.
    pub fn previous_components(
        &self,
        root: &Path,
        digest: &str,
        items: &mut [crate::components::Summary],
    ) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let mut stmt=self.conn.prepare("SELECT path,score FROM component_scores WHERE scan_id=(SELECT scans.id FROM scans JOIN projects ON projects.id=scans.project_id WHERE canonical_root=?1 AND json_extract(filter_snapshot_json,'$.digest')=?2 ORDER BY scans.id DESC LIMIT 1)")?;
        let prior = stmt
            .query_map(
                [
                    resolve_canonical_root(root).to_string_lossy().as_ref(),
                    digest,
                ],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)),
            )?
            .collect::<rusqlite::Result<std::collections::HashMap<_, _>>>()?;
        for c in items {
            c.previous_score = prior.get(&c.path).copied();
        }
        Ok(())
    }

    pub fn list_scans(
        &self,
        project_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ScanSummaryRow>> {
        self.list_scans_filtered(project_filter, None, None, limit)
    }

    /// Lists recorded scans with optional project, organization, and team filters (for company dashboards).
    pub fn list_scans_filtered(
        &self,
        project_filter: Option<&str>,
        org_filter: Option<&str>,
        team_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ScanSummaryRow>> {
        let project_id = self.resolve_project_filter(project_filter)?;
        if project_filter.is_some() && project_id.is_none() {
            return Ok(Vec::new());
        }

        let lim = limit.clamp(1, 1000) as i64;
        let sql = "
            SELECT
                s.id, s.scan_uuid, s.project_id, p.name, p.canonical_root,
                s.ecoscan_version, s.started_at, s.started_at_unix, s.target_path,
                s.duration_ms, s.files_scanned, s.lines_scanned, s.total_issues,
                s.critical_count, s.major_count, s.minor_count, s.info_count,
                s.remediation_minutes, s.eco_score, s.eco_grade,
                (s.eco_score - LAG(s.eco_score) OVER (PARTITION BY s.project_id ORDER BY s.id ASC)) AS score_delta,
                s.git_branch, s.git_commit, s.git_dirty,
                s.cloud_profile, s.est_kwh_year, s.est_co2_kg_year, s.est_savings_kg_year, s.sci_g_per_1k_req,
                s.org_name, s.team_name, s.service_name, s.environment,
                s.repo_topology, s.project_type, s.quality_gate_passed, s.est_savings_kwh_year
            FROM scans s
            JOIN projects p ON p.id = s.project_id
            WHERE (?1 IS NULL OR s.project_id = ?1)
              AND (?2 IS NULL OR LOWER(s.org_name) = LOWER(?2))
              AND (?3 IS NULL OR LOWER(s.team_name) = LOWER(?3))
            ORDER BY s.id DESC
            LIMIT ?4
        ";
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(
            params![project_id, org_filter, team_filter, lim],
            row_to_scan_summary,
        )?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Exports normalized dashboard JSON for company/team web portals.
    pub fn export_dashboard_payload(
        &self,
        project_filter: Option<&str>,
        org_filter: Option<&str>,
        team_filter: Option<&str>,
        limit: usize,
    ) -> Result<DashboardExportPayload> {
        let scans = self.list_scans_filtered(project_filter, org_filter, team_filter, limit)?;
        let orgs: BTreeSet<String> = scans.iter().filter_map(|s| s.org_name.clone()).collect();
        let teams: BTreeSet<String> = scans.iter().filter_map(|s| s.team_name.clone()).collect();
        let (exported_at, _) = utc_now_iso_and_unix();
        Ok(DashboardExportPayload {
            schema_version: format!("v{SCHEMA_VERSION}"),
            exported_at,
            organizations: orgs.into_iter().collect(),
            teams: teams.into_iter().collect(),
            total_scans: scans.len(),
            scans,
            telemetry_ready: true,
        })
    }

    /// Persists live runtime hardware/telemetry power samples for future dashboard correlation.
    pub fn record_telemetry_samples(&mut self, samples: &[TelemetrySample]) -> Result<usize> {
        if samples.is_empty() {
            return Ok(0);
        }
        let tx = self.conn.transaction()?;
        let rows: Vec<Vec<Value>> = samples
            .iter()
            .map(|s| {
                vec![
                    s.scan_id.map(Value::Integer).unwrap_or(Value::Null),
                    s.project_id.map(Value::Integer).unwrap_or(Value::Null),
                    Value::Text(s.provider.as_str().to_string()),
                    Value::Text(s.recorded_at.clone()),
                    Value::Text(s.node_or_host.clone()),
                    s.workload_name
                        .as_ref()
                        .map(|w| Value::Text(w.clone()))
                        .unwrap_or(Value::Null),
                    s.cpu_watts.map(Value::Real).unwrap_or(Value::Null),
                    s.ram_watts.map(Value::Real).unwrap_or(Value::Null),
                    s.gpu_watts.map(Value::Real).unwrap_or(Value::Null),
                    s.total_kwh.map(Value::Real).unwrap_or(Value::Null),
                    s.carbon_intensity_g_kwh
                        .map(Value::Real)
                        .unwrap_or(Value::Null),
                    s.measured_co2_g.map(Value::Real).unwrap_or(Value::Null),
                    Value::Text(s.metadata_json.clone()),
                ]
            })
            .collect();
        let inserted = rows.len();
        insert_batched_rows(
            &tx,
            "telemetry_samples",
            &[
                "scan_id",
                "project_id",
                "provider",
                "recorded_at",
                "node_or_host",
                "workload_name",
                "cpu_watts",
                "ram_watts",
                "gpu_watts",
                "total_kwh",
                "carbon_intensity_g_kwh",
                "measured_co2_g",
                "metadata_json",
            ],
            rows,
        )?;
        tx.commit()?;
        Ok(inserted)
    }

    /// Reconstructs a full `ScanReport` + metadata row for a historical scan ID or UUID prefix.
    pub fn load_scan_report(&self, scan_ref: &str) -> Result<Option<(ScanSummaryRow, ScanReport)>> {
        let summary = match self.find_scan_summary(scan_ref)? {
            Some(row) => row,
            None => return Ok(None),
        };

        let mut stmt = self.conn.prepare(
            "SELECT
                rule_id, reference_id, rule_name, source_framework, issue_category,
                rule_status, severity, language, file_path, row_num, col_num, end_col_num,
                message, suggested_fix, impact, remediation_cost, remediation_minutes, snippet
             FROM scan_findings
             WHERE scan_id = ?1
             ORDER BY file_path ASC, row_num ASC, col_num ASC
             LIMIT 100000",
        )?;
        let mut issues = Vec::new();
        let rows = stmt.query_map(params![summary.id], |r| {
            let src_raw: String = r.get(3)?;
            let cat_raw: String = r.get(4)?;
            let status_raw: String = r.get(5)?;
            let sev_raw: String = r.get(6)?;
            let lang_raw: String = r.get(7)?;
            Ok(Issue {
                rule_id: r.get(0)?,
                creedengo_id: r.get(1)?,
                title: r.get(2)?,
                source: parse_source_label(&src_raw),
                category: parse_category_label(&cat_raw),
                status: parse_status_label(&status_raw),
                severity: Severity::parse_filter(&sev_raw).unwrap_or(Severity::Minor),
                language: parse_language_label(&lang_raw),
                file: PathBuf::from(r.get::<_, String>(8)?),
                line: r.get::<_, i64>(9)? as usize,
                column: r.get::<_, i64>(10)? as usize,
                end_column: r.get::<_, i64>(11)? as usize,
                message: r.get(12)?,
                recommendation: r.get(13)?,
                impact: r.get(14)?,
                remediation_cost: r.get(15)?,
                remediation_minutes: r.get::<_, i64>(16)? as u32,
                snippet: r.get(17)?,
                tags: Vec::new(),
                pr_number: None,
                source_ref: String::new(),
            })
        })?;
        for r in rows {
            issues.push(r?);
        }

        let report = ScanReport {
            coverage: Default::default(),
            version: summary.ecoscan_version.clone(),
            root: PathBuf::from(&summary.target_path),
            files_scanned: summary.files_scanned,
            lines_scanned: summary.lines_scanned,
            duration_ms: summary.duration_ms,
            eco_score: summary.eco_score,
            eco_grade: summary.eco_grade.clone(),
            total_remediation_minutes: summary.remediation_minutes,
            issues,
        };
        Ok(Some((summary, report)))
    }

    /// Computes longitudinal sustainability statistics across recorded scans.
    pub fn compute_stats(
        &self,
        project_filter: Option<&str>,
        last_n: Option<usize>,
    ) -> Result<HistoryStats> {
        self.compute_stats_filtered(project_filter, None, None, last_n)
    }

    /// Computes organization/team/project scoped analytics for dashboards.
    pub fn compute_stats_filtered(
        &self,
        project_filter: Option<&str>,
        org_filter: Option<&str>,
        team_filter: Option<&str>,
        last_n: Option<usize>,
    ) -> Result<HistoryStats> {
        let limit = last_n.unwrap_or(100);
        let recent_scans =
            self.list_scans_filtered(project_filter, org_filter, team_filter, limit)?;
        let project_id = self.resolve_project_filter(project_filter)?;

        let projects_tracked: usize = self.conn.query_row(
            "SELECT COUNT(id) FROM projects WHERE (?1 IS NULL OR id = ?1)",
            params![project_id],
            |r| r.get::<_, i64>(0).map(|v| v as usize),
        )?;

        if recent_scans.is_empty() {
            return Ok(HistoryStats {
                total_scans: 0,
                projects_tracked,
                earliest_score: None,
                latest_score: None,
                best_score: None,
                worst_score: None,
                average_score: None,
                score_trend: Vec::new(),
                total_issues_latest: 0,
                issues_delta_since_first: 0,
                total_remediation_minutes_latest: 0,
                top_rules: Vec::new(),
                top_files: Vec::new(),
                by_framework: Vec::new(),
                by_category: Vec::new(),
                by_language: Vec::new(),
                recent_scans,
            });
        }

        let latest = &recent_scans[0];
        let earliest = recent_scans.last().unwrap();
        let score_trend: Vec<f64> = recent_scans.iter().rev().map(|s| s.eco_score).collect();
        let best_score = score_trend.iter().copied().reduce(f64::max);
        let worst_score = score_trend.iter().copied().reduce(f64::min);
        let avg_score = Some(
            ((score_trend.iter().sum::<f64>() / score_trend.len() as f64) * 10.0).round() / 10.0,
        );

        let scan_ids: Vec<i64> = recent_scans.iter().map(|s| s.id).collect();
        let id_csv = scan_ids
            .iter()
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(",");

        let top_rules = self.query_top_rules(&id_csv)?;
        let top_files = self.query_top_files(&id_csv, latest.id)?;
        let by_framework =
            self.query_latest_dimension(latest.id, "scan_framework_stats", "framework")?;
        let by_category =
            self.query_latest_dimension(latest.id, "scan_category_stats", "category")?;
        let by_language =
            self.query_latest_dimension(latest.id, "scan_language_stats", "language")?;

        Ok(HistoryStats {
            total_scans: recent_scans.len(),
            projects_tracked,
            earliest_score: Some(earliest.eco_score),
            latest_score: Some(latest.eco_score),
            best_score,
            worst_score,
            average_score: avg_score,
            score_trend,
            total_issues_latest: latest.total_issues,
            issues_delta_since_first: latest.total_issues as isize - earliest.total_issues as isize,
            total_remediation_minutes_latest: latest.remediation_minutes,
            top_rules,
            top_files,
            by_framework,
            by_category,
            by_language,
            recent_scans,
        })
    }

    /// Compares two recorded scans (defaults to previous vs latest when IDs are omitted).
    pub fn diff_scans(
        &self,
        base_ref: Option<&str>,
        head_ref: Option<&str>,
        project_filter: Option<&str>,
    ) -> Result<Option<ScanDiff>> {
        let (base, head) = match (base_ref, head_ref) {
            (Some(b), Some(h)) => {
                let Some(b_row) = self.find_scan_summary(b)? else {
                    anyhow::bail!("Unknown base scan ID '{}'", b);
                };
                let Some(h_row) = self.find_scan_summary(h)? else {
                    anyhow::bail!("Unknown head scan ID '{}'", h);
                };
                (b_row, h_row)
            }
            (None, None) => {
                let recent = self.list_scans(project_filter, 2)?;
                if recent.len() < 2 {
                    return Ok(None);
                }
                (recent[1].clone(), recent[0].clone())
            }
            _ => anyhow::bail!("Provide either both scan IDs (`ecoscan diff <base> <head>`) or omit both to compare the last two scans"),
        };

        let base_findings = self.load_diff_findings(base.id)?;
        let head_findings = self.load_diff_findings(head.id)?;

        let mut base_counts: HashMap<String, usize> = HashMap::new();
        for f in &base_findings {
            *base_counts.entry(f.fingerprint.clone()).or_insert(0) += 1;
        }
        let mut head_counts: HashMap<String, usize> = HashMap::new();
        for f in &head_findings {
            *head_counts.entry(f.fingerprint.clone()).or_insert(0) += 1;
        }

        let mut matched_base = base_counts.clone();
        let mut new_findings = Vec::new();
        let mut persistent_count = 0usize;
        for f in head_findings {
            if let Some(rem) = matched_base.get_mut(&f.fingerprint) {
                if *rem > 0 {
                    *rem -= 1;
                    persistent_count += 1;
                    continue;
                }
            }
            new_findings.push(f);
        }

        let mut matched_head = head_counts;
        let mut resolved_findings = Vec::new();
        for f in base_findings {
            if let Some(rem) = matched_head.get_mut(&f.fingerprint) {
                if *rem > 0 {
                    *rem -= 1;
                    continue;
                }
            }
            resolved_findings.push(f);
        }

        Ok(Some(ScanDiff {
            score_delta: ((head.eco_score - base.eco_score) * 10.0).round() / 10.0,
            files_delta: head.files_scanned as isize - base.files_scanned as isize,
            remediation_delta: head.remediation_minutes as i64 - base.remediation_minutes as i64,
            base_scan: base,
            head_scan: head,
            persistent_count,
            new_findings,
            resolved_findings,
        }))
    }

    /// Removes recorded scans, either all or keeping the most recent `keep_last`.
    pub fn clear_history(
        &mut self,
        project_filter: Option<&str>,
        keep_last: Option<usize>,
    ) -> Result<usize> {
        let project_id = self.resolve_project_filter(project_filter)?;
        if project_filter.is_some() && project_id.is_none() {
            return Ok(0);
        }

        let deleted = if let Some(keep) = keep_last {
            let keep_i64 = keep as i64;
            self.conn.execute(
                "DELETE FROM scans
                 WHERE (?1 IS NULL OR project_id = ?1)
                   AND id NOT IN (
                     SELECT id FROM scans
                     WHERE (?1 IS NULL OR project_id = ?1)
                     ORDER BY id DESC LIMIT ?2
                   )",
                params![project_id, keep_i64],
            )?
        } else {
            self.conn.execute(
                "DELETE FROM scans WHERE (?1 IS NULL OR project_id = ?1)",
                params![project_id],
            )?
        };
        Ok(deleted)
    }

    fn resolve_project_filter(&self, project_filter: Option<&str>) -> Result<Option<i64>> {
        let Some(raw) = project_filter else {
            return Ok(None);
        };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let path_candidate = resolve_canonical_root(Path::new(trimmed))
            .display()
            .to_string();
        if let Some(id) = self
            .conn
            .query_row(
                "SELECT id FROM projects WHERE canonical_root = ?1 LIMIT 1",
                params![path_candidate],
                |r| r.get::<_, i64>(0),
            )
            .optional()?
        {
            return Ok(Some(id));
        }

        let like_pat = format!("%{}%", trimmed.to_ascii_lowercase());
        self.conn
            .query_row(
                "SELECT id FROM projects
                 WHERE LOWER(name) = LOWER(?1) OR LOWER(canonical_root) LIKE ?2
                 ORDER BY last_seen_at DESC LIMIT 1",
                params![trimmed, like_pat],
                |r| r.get::<_, i64>(0),
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn saved_carbon(
        &self,
        id: i64,
    ) -> Result<(Option<CarbonEstimateReport>, Option<serde_json::Value>)> {
        let (annual, window): (Option<String>, Option<String>) = self.conn.query_row(
            "SELECT carbon_snapshot,measurement FROM scans WHERE id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok((
            annual.as_deref().map(serde_json::from_str).transpose()?,
            window.as_deref().map(serde_json::from_str).transpose()?,
        ))
    }

    pub fn find_scan_summary(&self, scan_ref: &str) -> Result<Option<ScanSummaryRow>> {
        let trimmed = scan_ref.trim().trim_start_matches('#');
        let numeric_id: Option<i64> = trimmed.parse().ok();
        if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
            return Ok(None);
        }
        let uuid_prefix = format!("{trimmed}%");

        let sql = "
            SELECT
                s.id, s.scan_uuid, s.project_id, p.name, p.canonical_root,
                s.ecoscan_version, s.started_at, s.started_at_unix, s.target_path,
                s.duration_ms, s.files_scanned, s.lines_scanned, s.total_issues,
                s.critical_count, s.major_count, s.minor_count, s.info_count,
                s.remediation_minutes, s.eco_score, s.eco_grade,
                NULL AS score_delta,
                s.git_branch, s.git_commit, s.git_dirty,
                s.cloud_profile, s.est_kwh_year, s.est_co2_kg_year, s.est_savings_kg_year, s.sci_g_per_1k_req,
                s.org_name, s.team_name, s.service_name, s.environment,
                s.repo_topology, s.project_type, s.quality_gate_passed, s.est_savings_kwh_year
            FROM scans s
            JOIN projects p ON p.id = s.project_id
            WHERE (?1 IS NOT NULL AND s.id = ?1) OR s.scan_uuid LIKE ?2
            ORDER BY CASE WHEN s.id = ?1 THEN 0 ELSE 1 END, s.id DESC
            LIMIT 1
        ";
        self.conn
            .query_row(sql, params![numeric_id, uuid_prefix], row_to_scan_summary)
            .optional()
            .map_err(Into::into)
    }

    fn load_diff_findings(&self, scan_id: i64) -> Result<Vec<DiffFinding>> {
        let mut stmt = self.conn.prepare(
            "SELECT fingerprint, rule_id, rule_name, source_framework, severity,
                    file_path, row_num, col_num, message, suggested_fix
             FROM scan_findings
             WHERE scan_id = ?1
             ORDER BY id ASC LIMIT 100000",
        )?;
        let rows = stmt.query_map(params![scan_id], |r| {
            Ok(DiffFinding {
                fingerprint: r.get(0)?,
                rule_id: r.get(1)?,
                rule_name: r.get(2)?,
                source_framework: r.get(3)?,
                severity: r.get(4)?,
                file_path: r.get(5)?,
                row_num: r.get::<_, i64>(6)? as usize,
                col_num: r.get::<_, i64>(7)? as usize,
                message: r.get(8)?,
                suggested_fix: r.get(9)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    fn query_top_rules(&self, id_csv: &str) -> Result<Vec<RuleAggregateStat>> {
        let sql = format!(
            "SELECT rule_id, MAX(rule_name), MAX(source_framework), COUNT(id) AS hits, COUNT(DISTINCT scan_id) AS scans_cnt
             FROM scan_findings
             WHERE scan_id IN ({id_csv})
             GROUP BY rule_id
             ORDER BY hits DESC, rule_id ASC
             LIMIT 10"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], |r| {
            Ok(RuleAggregateStat {
                rule_id: r.get(0)?,
                rule_name: r.get(1)?,
                source_framework: r.get(2)?,
                total_hits: r.get::<_, i64>(3)? as usize,
                scans_affected: r.get::<_, i64>(4)? as usize,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    fn query_top_files(&self, id_csv: &str, latest_scan_id: i64) -> Result<Vec<FileHotspotStat>> {
        let sql = format!(
            "SELECT
                file_path,
                MAX(language),
                SUM(issue_count) AS total_hits,
                SUM(CASE WHEN scan_id = ?1 THEN issue_count ELSE 0 END) AS latest_hits,
                SUM(CASE WHEN scan_id = ?1 THEN remediation_minutes ELSE 0 END) AS latest_mins
             FROM scan_file_hotspots
             WHERE scan_id IN ({id_csv})
             GROUP BY file_path
             ORDER BY latest_hits DESC, total_hits DESC, file_path ASC
             LIMIT 10"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![latest_scan_id], |r| {
            Ok(FileHotspotStat {
                file_path: r.get(0)?,
                language: r.get(1)?,
                total_hits: r.get::<_, i64>(2)? as usize,
                latest_hits: r.get::<_, i64>(3)? as usize,
                remediation_minutes: r.get::<_, i64>(4)? as u32,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    fn query_latest_dimension(
        &self,
        scan_id: i64,
        table: &str,
        col_name: &str,
    ) -> Result<Vec<NamedStat>> {
        let sql = format!(
            "SELECT {col_name}, issue_count, remediation_minutes
             FROM {table}
             WHERE scan_id = ?1
             ORDER BY issue_count DESC, {col_name} ASC
             LIMIT 50"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![scan_id], |r| {
            Ok(NamedStat {
                name: r.get(0)?,
                count: r.get::<_, i64>(1)? as usize,
                remediation_minutes: r.get::<_, i64>(2)? as u32,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Clears cached per-file incremental scan entries (for a single repo or globally).
    pub fn clear_file_cache(&mut self, canonical_root: Option<&str>) -> Result<usize> {
        let deleted = match canonical_root {
            Some(root) => self.conn.execute(
                "DELETE FROM file_scan_cache WHERE canonical_root = ?1",
                params![root],
            )?,
            None => self
                .conn
                .execute("DELETE FROM file_scan_cache WHERE 1=1", [])?,
        };
        Ok(deleted)
    }

    fn resolve_cache_root_filter(&self, project_filter: Option<&str>) -> Result<Option<String>> {
        let Some(raw) = project_filter else {
            return Ok(None);
        };
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        if let Some(pid) = self.resolve_project_filter(Some(trimmed))? {
            if let Some(root) = self
                .conn
                .query_row(
                    "SELECT canonical_root FROM projects WHERE id = ?1 LIMIT 1",
                    params![pid],
                    |r| r.get::<_, String>(0),
                )
                .optional()?
            {
                return Ok(Some(root));
            }
        }
        Ok(Some(
            resolve_canonical_root(Path::new(trimmed))
                .display()
                .to_string(),
        ))
    }

    /// Computes aggregate statistics and per-project breakdowns for the incremental file cache.
    pub fn cache_stats(&self, project_filter: Option<&str>) -> Result<CacheStatsReport> {
        let root_filter = self.resolve_cache_root_filter(project_filter)?;
        let (total_entries, total_cached_lines, total_payload_bytes, oldest, newest) =
            self.conn.query_row(
                "SELECT COUNT(*),
                        COALESCE(SUM(lines_scanned), 0),
                        COALESCE(SUM(LENGTH(issues_json) + LENGTH(call_summary_json) + LENGTH(dead_code_summary_json)), 0),
                        MIN(updated_at_unix),
                        MAX(updated_at_unix)
                 FROM file_scan_cache
                 WHERE (?1 IS NULL OR canonical_root = ?1)
                 LIMIT 1",
                params![root_filter],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?.max(0) as usize,
                        r.get::<_, i64>(1)?.max(0) as usize,
                        r.get::<_, i64>(2)?.max(0) as usize,
                        r.get::<_, Option<i64>>(3)?,
                        r.get::<_, Option<i64>>(4)?,
                    ))
                },
            )?;

        let mut stmt = self.conn.prepare(
            "SELECT canonical_root,
                    COUNT(*),
                    COALESCE(SUM(lines_scanned), 0),
                    COALESCE(SUM(LENGTH(issues_json) + LENGTH(call_summary_json) + LENGTH(dead_code_summary_json)), 0),
                    MAX(updated_at_unix)
             FROM file_scan_cache
             WHERE (?1 IS NULL OR canonical_root = ?1)
             GROUP BY canonical_root
             ORDER BY COUNT(*) DESC
             LIMIT 200",
        )?;
        let rows = stmt.query_map(params![root_filter], |r| {
            Ok(CacheProjectSummary {
                canonical_root: r.get(0)?,
                entries: r.get::<_, i64>(1)?.max(0) as usize,
                cached_lines: r.get::<_, i64>(2)?.max(0) as usize,
                payload_bytes: r.get::<_, i64>(3)?.max(0) as usize,
                last_updated_unix: r.get::<_, i64>(4)?,
            })
        })?;
        let mut projects = Vec::new();
        for row in rows {
            projects.push(row?);
        }

        let total_scans_stored: usize = self
            .conn
            .query_row("SELECT COUNT(*) FROM scans LIMIT 1", [], |r| {
                r.get::<_, i64>(0)
            })?
            .max(0) as usize;
        let total_benchmark_runs: usize = self
            .conn
            .query_row("SELECT COUNT(*) FROM benchmark_runs LIMIT 1", [], |r| {
                r.get::<_, i64>(0)
            })?
            .max(0) as usize;
        let db_size_bytes = fs::metadata(&self.path)
            .map(|m| m.len())
            .unwrap_or_else(|_| self.sqlite_bytes_used().max(0) as u64);

        Ok(CacheStatsReport {
            db_path: self.path.display().to_string(),
            db_size_bytes,
            total_entries,
            distinct_projects: projects.len(),
            total_cached_lines,
            total_payload_bytes,
            total_scans_stored,
            total_benchmark_runs,
            oldest_entry_unix: oldest,
            newest_entry_unix: newest,
            projects,
        })
    }

    /// Prunes stale (older than `older_than_days`) and/or deleted-on-disk incremental cache entries.
    pub fn prune_file_cache(
        &mut self,
        project_filter: Option<&str>,
        older_than_days: Option<u64>,
        remove_missing: bool,
    ) -> Result<CachePruneReport> {
        let root_filter = self.resolve_cache_root_filter(project_filter)?;
        let (_, now_unix) = utc_now_iso_and_unix();

        let removed_expired = if let Some(days) = older_than_days {
            let cutoff = now_unix.saturating_sub((days as i64).saturating_mul(86_400));
            self.conn.execute(
                "DELETE FROM file_scan_cache
                 WHERE (?1 IS NULL OR canonical_root = ?1)
                   AND updated_at_unix < ?2",
                params![root_filter, cutoff],
            )?
        } else {
            0
        };

        let removed_missing_files = if remove_missing {
            let missing_keys = {
                let mut stmt = self.conn.prepare(
                    "SELECT canonical_root, rel_path, filter_hash
                     FROM file_scan_cache
                     WHERE (?1 IS NULL OR canonical_root = ?1)
                     LIMIT 250000",
                )?;
                let mut rows = stmt.query(params![root_filter])?;
                let mut missing = Vec::new();
                while let Some(r) = rows.next()? {
                    let root: String = r.get(0)?;
                    let rel: String = r.get(1)?;
                    let hash: String = r.get(2)?;
                    if !Path::new(&root).join(&rel).is_file() {
                        missing.push((root, rel, hash));
                    }
                }
                missing
            };
            delete_missing_cache_keys(&mut self.conn, &missing_keys)?
        } else {
            0
        };

        let remaining_entries: usize = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM file_scan_cache WHERE (?1 IS NULL OR canonical_root = ?1) LIMIT 1",
                params![root_filter],
                |r| r.get::<_, i64>(0),
            )?
            .max(0) as usize;

        Ok(CachePruneReport {
            removed_entries: removed_expired + removed_missing_files,
            removed_expired,
            removed_missing_files,
            remaining_entries,
        })
    }

    /// Prunes expired scan records, orphaned project/telemetry rows, stale cache entries, and vacuums.
    pub fn prune_history(
        &mut self,
        project_filter: Option<&str>,
        keep_last: Option<usize>,
        older_than_days: Option<u64>,
        vacuum: bool,
    ) -> Result<HistoryPruneReport> {
        let project_id = self.resolve_project_filter(project_filter)?;
        let filter_unmatched = project_filter.is_some() && project_id.is_none();
        let (_, now_unix) = utc_now_iso_and_unix();
        let bytes_before = self.sqlite_bytes_used();

        let mut deleted_scans = 0usize;
        if !filter_unmatched {
            if let Some(days) = older_than_days {
                let cutoff = now_unix.saturating_sub((days as i64).saturating_mul(86_400));
                deleted_scans += self.conn.execute(
                    "DELETE FROM scans
                     WHERE (?1 IS NULL OR project_id = ?1)
                       AND started_at_unix < ?2",
                    params![project_id, cutoff],
                )?;
            }
            if let Some(keep) = keep_last {
                deleted_scans += self.clear_history(project_filter, Some(keep))?;
            }
        }

        let deleted_orphaned_telemetry = self.conn.execute(
            "DELETE FROM telemetry_samples
             WHERE project_id NOT IN (SELECT id FROM projects)
                OR project_id NOT IN (SELECT DISTINCT project_id FROM scans)",
            [],
        )?;

        let deleted_orphaned_projects = self.conn.execute(
            "DELETE FROM projects
             WHERE id NOT IN (SELECT DISTINCT project_id FROM scans)",
            [],
        )?;

        let cache_days = older_than_days.or(Some(30));
        let pruned_cache = self
            .prune_file_cache(project_filter, cache_days, true)?
            .removed_entries;

        if vacuum {
            self.conn.execute_batch("VACUUM;")?;
        }
        let bytes_after = self.sqlite_bytes_used();

        Ok(HistoryPruneReport {
            deleted_scans,
            deleted_orphaned_projects,
            deleted_orphaned_telemetry,
            pruned_cache_entries: pruned_cache,
            vacuum_reclaimed_bytes: (bytes_before - bytes_after).max(0),
        })
    }

    fn sqlite_bytes_used(&self) -> i64 {
        let page_count: i64 = self
            .conn
            .pragma_query_value(None, "page_count", |r| r.get(0))
            .unwrap_or(0);
        let page_size: i64 = self
            .conn
            .pragma_query_value(None, "page_size", |r| r.get(0))
            .unwrap_or(4096);
        page_count.saturating_mul(page_size)
    }

    /// Inserts a benchmark measurement into SQLite `benchmark_runs` and returns its row ID.
    pub fn record_benchmark_run(&mut self, run: &BenchmarkRunRecord) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO benchmark_runs (
                command_line, command_hash, working_dir, executed_at, executed_at_unix,
                iterations, warmup_runs, exit_code, wall_ms_mean, wall_ms_min, wall_ms_max,
                cpu_time_ms_mean, avg_cpu_percent, peak_rss_kb, est_energy_mwh,
                est_co2_mg, cloud_profile, grid_intensity, git_commit
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
            params![
                run.command_line,
                run.command_hash,
                run.working_dir,
                run.executed_at,
                run.executed_at_unix,
                run.iterations as i64,
                run.warmup_runs as i64,
                run.exit_code,
                run.wall_ms_mean,
                run.wall_ms_min,
                run.wall_ms_max,
                run.cpu_time_ms_mean,
                run.avg_cpu_percent,
                run.peak_rss_kb.min(i64::MAX as u64) as i64,
                run.est_energy_mwh,
                run.est_co2_mg,
                run.cloud_profile,
                run.grid_intensity,
 run.git_commit,
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Fetches the most recent stored benchmark run matching `command_hash`.
    pub fn latest_benchmark_for_command(
        &self,
        command_hash: &str,
    ) -> Result<Option<BenchmarkRunRecord>> {
        self.conn
            .query_row(
                "SELECT id, command_line, command_hash, working_dir, executed_at,
                        executed_at_unix, iterations, warmup_runs, exit_code,
                        wall_ms_mean, wall_ms_min, wall_ms_max, cpu_time_ms_mean,
                        avg_cpu_percent, peak_rss_kb, est_energy_mwh, est_co2_mg,
                        cloud_profile, grid_intensity, git_commit
                 FROM benchmark_runs
                 WHERE command_hash = ?1
                 ORDER BY id DESC
                 LIMIT 1",
                params![command_hash],
                |r| {
                    Ok(BenchmarkRunRecord {
                        id: r.get(0)?,
                        command_line: r.get(1)?,
                        command_hash: r.get(2)?,
                        working_dir: r.get(3)?,
                        executed_at: r.get(4)?,
                        executed_at_unix: r.get(5)?,
                        iterations: r.get::<_, i64>(6)?.max(0) as usize,
                        warmup_runs: r.get::<_, i64>(7)?.max(0) as usize,
                        exit_code: r.get(8)?,
                        wall_ms_mean: r.get(9)?,
                        wall_ms_min: r.get(10)?,
                        wall_ms_max: r.get(11)?,
                        cpu_time_ms_mean: r.get(12)?,
                        avg_cpu_percent: r.get(13)?,
                        peak_rss_kb: r.get::<_, i64>(14)?.max(0) as u64,
                        est_energy_mwh: r.get(15)?,
                        est_co2_mg: r.get(16)?,
                        cloud_profile: r.get(17)?,
                        grid_intensity: r.get(18)?,
                        git_commit: r.get(19)?,
                    })
                },
            )
            .optional()
            .map_err(Into::into)
    }
}

impl ScanCacheBackend for HistoryStore {
    fn load_project_cache(
        &self,
        canonical_root: &str,
        filter_hash: &str,
    ) -> Result<HashMap<String, CachedFileEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT rel_path, file_size, mtime_nanos, content_sha256, lines_scanned,
                    issues_json, call_summary_json, dead_code_summary_json
             FROM file_scan_cache
             WHERE canonical_root = ?1 AND filter_hash = ?2
             LIMIT 250000",
        )?;
        let rows = stmt.query_map(params![canonical_root, filter_hash], |r| {
            Ok(CachedFileEntry {
                rel_path: r.get(0)?,
                file_size: r.get::<_, i64>(1)?.max(0) as u64,
                mtime_nanos: r.get(2)?,
                content_sha256: r.get(3)?,
                lines_scanned: r.get::<_, i64>(4)?.max(0) as usize,
                issues_json: r.get(5)?,
                call_summary_json: r.get(6)?,
                dead_code_summary_json: r.get(7)?,
            })
        })?;
        let mut out = HashMap::new();
        for row in rows {
            let entry = row?;
            out.insert(entry.rel_path.clone(), entry);
        }
        Ok(out)
    }

    fn upsert_project_cache(
        &mut self,
        canonical_root: &str,
        filter_hash: &str,
        entries: &[CachedFileEntry],
    ) -> Result<()> {
        if entries.is_empty() {
            return Ok(());
        }
        let (_, now_unix) = utc_now_iso_and_unix();
        let tx = self.conn.transaction()?;
        const MAX_ROWS_PER_BATCH: usize = 250;
        for chunk in entries.chunks(MAX_ROWS_PER_BATCH) {
            upsert_cache_chunk(&tx, canonical_root, filter_hash, chunk, now_unix)?;
        }
        tx.commit()?;
        Ok(())
    }
}

fn upsert_cache_chunk(
    tx: &rusqlite::Transaction<'_>,
    canonical_root: &str,
    filter_hash: &str,
    chunk: &[CachedFileEntry],
    now_unix: i64,
) -> Result<()> {
    let single_row_ph = "(?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";
    let placeholders = vec![single_row_ph; chunk.len()].join(", ");
    let sql = format!(
        "INSERT OR REPLACE INTO file_scan_cache (
            canonical_root, rel_path, filter_hash, file_size, mtime_nanos,
            content_sha256, lines_scanned, issues_json, call_summary_json,
            dead_code_summary_json, updated_at_unix
        ) VALUES {placeholders}"
    );
    let mut flat: Vec<Value> = Vec::with_capacity(chunk.len() * 11);
    for e in chunk {
        flat.push(Value::Text(canonical_root.to_string()));
        flat.push(Value::Text(e.rel_path.clone()));
        flat.push(Value::Text(filter_hash.to_string()));
        flat.push(Value::Integer(e.file_size.min(i64::MAX as u64) as i64));
        flat.push(Value::Integer(e.mtime_nanos));
        flat.push(Value::Text(e.content_sha256.clone()));
        flat.push(Value::Integer(e.lines_scanned as i64));
        flat.push(Value::Text(e.issues_json.clone()));
        flat.push(Value::Text(e.call_summary_json.clone()));
        flat.push(Value::Text(e.dead_code_summary_json.clone()));
        flat.push(Value::Integer(now_unix));
    }
    tx.execute(&sql, params_from_iter(flat))?;
    Ok(())
}

struct SeverityCounts {
    critical: usize,
    major: usize,
    minor: usize,
    info: usize,
}

impl SeverityCounts {
    fn from_issues(issues: &[Issue]) -> Self {
        let mut counts = Self {
            critical: 0,
            major: 0,
            minor: 0,
            info: 0,
        };
        for issue in issues {
            match issue.severity {
                Severity::Critical => counts.critical += 1,
                Severity::Major => counts.major += 1,
                Severity::Minor => counts.minor += 1,
                Severity::Info => counts.info += 1,
            }
        }
        counts
    }
}

fn insert_batched_rows(
    tx: &rusqlite::Transaction<'_>,
    table: &str,
    columns: &[&str],
    rows: Vec<Vec<Value>>,
) -> Result<()> {
    if rows.is_empty() || columns.is_empty() {
        return Ok(());
    }
    const MAX_ROWS_PER_BATCH: usize = 400;
    let cols_sql = columns.join(", ");
    let single_row_ph = format!("({})", vec!["?"; columns.len()].join(", "));

    for chunk in rows.chunks(MAX_ROWS_PER_BATCH) {
        let placeholders = vec![single_row_ph.as_str(); chunk.len()].join(", ");
        let sql = format!("INSERT INTO {table} ({cols_sql}) VALUES {placeholders}");
        let flat_params: Vec<Value> = chunk.iter().flatten().cloned().collect();
        exec_single_batch(tx, &sql, flat_params)?;
    }
    Ok(())
}

fn exec_single_batch(
    tx: &rusqlite::Transaction<'_>,
    sql: &str,
    flat_params: Vec<Value>,
) -> Result<()> {
    tx.execute(sql, params_from_iter(flat_params))?;
    Ok(())
}

fn delete_missing_cache_keys(
    conn: &mut Connection,
    keys: &[(String, String, String)],
) -> Result<usize> {
    if keys.is_empty() {
        return Ok(0);
    }
    const MAX_KEYS_PER_BATCH: usize = 200;
    let tx = conn.transaction()?;
    let mut removed = 0usize;
    for chunk in keys.chunks(MAX_KEYS_PER_BATCH) {
        let clauses =
            vec!["(canonical_root = ? AND rel_path = ? AND filter_hash = ?)"; chunk.len()]
                .join(" OR ");
        let sql = format!("DELETE FROM file_scan_cache WHERE {clauses}");
        let mut flat: Vec<Value> = Vec::with_capacity(chunk.len() * 3);
        for (root, rel, hash) in chunk {
            flat.push(Value::Text(root.clone()));
            flat.push(Value::Text(rel.clone()));
            flat.push(Value::Text(hash.clone()));
        }
        removed += exec_delete_batch(&tx, &sql, flat)?;
    }
    tx.commit()?;
    Ok(removed)
}

fn exec_delete_batch(
    tx: &rusqlite::Transaction<'_>,
    sql: &str,
    flat_params: Vec<Value>,
) -> Result<usize> {
    Ok(tx.execute(sql, params_from_iter(flat_params))?)
}

fn insert_dimension_stats(
    tx: &rusqlite::Transaction<'_>,
    scan_id: i64,
    table: &str,
    col_name: &str,
    map: &HashMap<&str, (usize, u32)>,
) -> Result<()> {
    let ordered: BTreeMap<&&str, &(usize, u32)> = map.iter().collect();
    let rows: Vec<Vec<Value>> = ordered
        .into_iter()
        .map(|(key, (cnt, mins))| {
            vec![
                Value::Integer(scan_id),
                Value::Text((*key).to_string()),
                Value::Integer(*cnt as i64),
                Value::Integer(*mins as i64),
            ]
        })
        .collect();
    insert_batched_rows(
        tx,
        table,
        &["scan_id", col_name, "issue_count", "remediation_minutes"],
        rows,
    )
}

struct PriorScanMeta {
    id: i64,
    started_at: String,
    eco_score: f64,
    eco_grade: String,
    total_issues: usize,
    est_kwh_year: Option<f64>,
    est_co2_kg_year: Option<f64>,
    est_savings_kwh_year: Option<f64>,
    est_savings_kg_year: Option<f64>,
    git_commit: Option<String>,
}

fn compute_prior_scan_delta(
    conn: &Connection,
    project_id: i64,
    report: &ScanReport,
    prepared: &[(String, String, &Issue)],
    carbon: Option<&CarbonEstimateReport>,
    digest: Option<&str>,
) -> Result<Option<ScanDeltaSummary>> {
    let prev: Option<PriorScanMeta> = conn
        .query_row(
            "SELECT id, started_at, eco_score, eco_grade, total_issues,
                    CASE WHEN carbon_snapshot IS NOT NULL THEN est_kwh_year END,
                    CASE WHEN carbon_snapshot IS NOT NULL THEN est_co2_kg_year END,
                    CASE WHEN carbon_snapshot IS NOT NULL THEN est_savings_kwh_year END,
                    CASE WHEN carbon_snapshot IS NOT NULL THEN est_savings_kg_year END, git_commit
             FROM scans WHERE project_id = ?1 AND (?2 IS NULL OR json_extract(filter_snapshot_json,'$.digest')=?2) ORDER BY id DESC LIMIT 1",
            params![project_id,digest],
            |r| {
                Ok(PriorScanMeta {
                    id: r.get(0)?,
                    started_at: r.get(1)?,
                    eco_score: r.get(2)?,
                    eco_grade: r.get(3)?,
                    total_issues: r.get::<_, i64>(4)? as usize,
                    est_kwh_year: r.get(5)?,
                    est_co2_kg_year: r.get(6)?,
                    est_savings_kwh_year: r.get(7)?,
                    est_savings_kg_year: r.get(8)?,
                    git_commit: r.get(9)?,
                })
            },
        )
        .optional()?;
    let Some(prev) = prev else {
        return Ok(None);
    };

    let mut prev_fps: HashMap<String, usize> = HashMap::new();
    {
        let mut stmt =
            conn.prepare("SELECT fingerprint FROM scan_findings WHERE scan_id = ?1 LIMIT 100000")?;
        let mut rows = stmt.query(params![prev.id])?;
        while let Some(r) = rows.next()? {
            let fp: String = r.get(0)?;
            *prev_fps.entry(fp).or_insert(0) += 1;
        }
    }
    let (new_cnt, resolved_cnt, persistent_cnt) =
        compute_fingerprint_multiset_delta(&prev_fps, prepared);
    let kwh_delta = carbon
        .zip(prev.est_kwh_year)
        .map(|(c, pk)| ((c.baseline_total_kwh_year - pk) * 100.0).round() / 100.0);
    let co2_delta = carbon
        .zip(prev.est_co2_kg_year)
        .map(|(c, pc)| ((c.baseline_total_co2_kg_year - pc) * 100.0).round() / 100.0);
    let savings_kwh_delta = carbon
        .zip(prev.est_savings_kwh_year)
        .map(|(c, ps)| ((c.kwh_saved_year - ps) * 100.0).round() / 100.0);

    Ok(Some(ScanDeltaSummary {
        previous_scan_id: prev.id,
        previous_started_at: prev.started_at,
        previous_eco_score: prev.eco_score,
        previous_eco_grade: prev.eco_grade,
        previous_total_issues: prev.total_issues,
        previous_est_kwh_year: prev.est_kwh_year,
        previous_est_co2_kg_year: prev.est_co2_kg_year,
        previous_est_savings_kwh_year: prev.est_savings_kwh_year,
        previous_est_savings_kg_year: prev.est_savings_kg_year,
        previous_git_commit: prev.git_commit,
        score_delta: ((report.eco_score - prev.eco_score) * 10.0).round() / 10.0,
        issues_delta: report.issues.len() as isize - prev.total_issues as isize,
        kwh_delta,
        co2_delta,
        savings_kwh_delta,
        new_findings: new_cnt,
        resolved_findings: resolved_cnt,
        persistent_findings: persistent_cnt,
    }))
}

fn row_to_scan_summary(r: &rusqlite::Row<'_>) -> rusqlite::Result<ScanSummaryRow> {
    Ok(ScanSummaryRow {
        id: r.get(0)?,
        scan_uuid: r.get(1)?,
        project_id: r.get(2)?,
        project_name: r.get(3)?,
        canonical_root: r.get(4)?,
        ecoscan_version: r.get(5)?,
        started_at: r.get(6)?,
        started_at_unix: r.get(7)?,
        target_path: r.get(8)?,
        duration_ms: r.get::<_, i64>(9)? as u64,
        files_scanned: r.get::<_, i64>(10)? as usize,
        lines_scanned: r.get::<_, i64>(11)? as usize,
        total_issues: r.get::<_, i64>(12)? as usize,
        critical_count: r.get::<_, i64>(13)? as usize,
        major_count: r.get::<_, i64>(14)? as usize,
        minor_count: r.get::<_, i64>(15)? as usize,
        info_count: r.get::<_, i64>(16)? as usize,
        remediation_minutes: r.get::<_, i64>(17)? as u32,
        eco_score: r.get(18)?,
        eco_grade: r.get(19)?,
        score_delta: r.get(20)?,
        git_branch: r.get(21)?,
        git_commit: r.get(22)?,
        git_dirty: r.get::<_, i32>(23)? != 0,
        cloud_profile: r.get(24)?,
        est_kwh_year: r.get(25)?,
        est_co2_kg_year: r.get(26)?,
        est_savings_kg_year: r.get(27)?,
        sci_g_per_1k_req: r.get(28)?,
        org_name: r.get(29)?,
        team_name: r.get(30)?,
        service_name: r.get(31)?,
        environment: r.get(32)?,
        repo_topology: r.get(33)?,
        project_type: r.get(34)?,
        quality_gate_passed: r.get::<_, Option<i32>>(35)?.map(|v| v != 0),
        est_savings_kwh_year: r.get(36).unwrap_or(None),
    })
}

fn ensure_scans_carbon_columns(tx: &rusqlite::Transaction<'_>) -> Result<()> {
    ensure_columns(
        tx,
        "scans",
        &[
            ("cloud_profile", "TEXT"),
            ("est_kwh_year", "REAL"),
            ("est_co2_kg_year", "REAL"),
            ("est_savings_kg_year", "REAL"),
            ("est_savings_kwh_year", "REAL"),
            ("sci_g_per_1k_req", "REAL"),
        ],
    )
}

fn ensure_v3_columns(tx: &rusqlite::Transaction<'_>) -> Result<()> {
    ensure_columns(
        tx,
        "scans",
        &[
            ("org_name", "TEXT"),
            ("team_name", "TEXT"),
            ("service_name", "TEXT"),
            ("environment", "TEXT"),
            ("repo_topology", "TEXT"),
            ("project_type", "TEXT"),
            ("build_systems_json", "TEXT"),
            ("frameworks_json", "TEXT"),
            ("languages_json", "TEXT"),
            ("quality_gate_passed", "INTEGER"),
        ],
    )
}

fn ensure_columns(
    tx: &rusqlite::Transaction<'_>,
    table: &str,
    additions: &[(&str, &str)],
) -> Result<()> {
    let mut existing = std::collections::HashSet::new();
    {
        let mut stmt = tx.prepare(&format!("PRAGMA table_info({table})"))?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let name: String = row.get(1)?;
            existing.insert(name);
        }
    }
    let mut batch_ddl = String::new();
    for (col, ty) in additions {
        if !existing.contains(*col) {
            batch_ddl.push_str(&format!("ALTER TABLE {table} ADD COLUMN {col} {ty};\n"));
        }
    }
    if !batch_ddl.is_empty() {
        tx.execute_batch(&batch_ddl)?;
    }
    Ok(())
}

pub fn resolve_canonical_root(path: &Path) -> PathBuf {
    let target = if path.is_file() {
        path.parent().unwrap_or(path)
    } else {
        path
    };
    fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf())
}

pub fn derive_project_name(canonical: &Path, remote: Option<&str>) -> String {
    if let Some(dir_name) = canonical.file_name().and_then(|n| n.to_str()) {
        if !dir_name.is_empty() {
            return dir_name.to_string();
        }
    }
    if let Some(url) = remote {
        if let Some(seg) = url.trim_end_matches('/').rsplit('/').next() {
            return seg.trim_end_matches(".git").to_string();
        }
    }
    "default-project".to_string()
}

pub fn derive_repo_display_name(canonical: &Path, remote: Option<&str>) -> String {
    if let Some(url) = remote {
        let trimmed = url.trim().trim_end_matches('/').trim_end_matches(".git");
        if let Some((_, path_part)) = trimmed.split_once("://") {
            let parts: Vec<&str> = path_part.split('/').collect();
            if parts.len() >= 3 {
                return format!("{}/{}", parts[parts.len() - 2], parts[parts.len() - 1]);
            }
            if let Some(last) = parts.last() {
                if !last.is_empty() {
                    return (*last).to_string();
                }
            }
        } else if let Some((_, path_part)) = trimmed.split_once(':') {
            if !path_part.is_empty() {
                return path_part.to_string();
            }
        }
    }
    derive_project_name(canonical, remote)
}

fn normalize_relative_path(scan_root: &Path, canonical_root: &Path, file: &Path) -> String {
    if let Ok(rel) = file.strip_prefix(scan_root) {
        let s = rel.to_string_lossy().replace('\\', "/");
        if !s.is_empty() {
            return s;
        }
    }
    if let Ok(abs_file) = fs::canonicalize(file) {
        if let Ok(rel) = abs_file.strip_prefix(canonical_root) {
            return rel.to_string_lossy().replace('\\', "/");
        }
    }
    file.to_string_lossy().replace('\\', "/")
}

/// Deterministic 64-bit FNV-1a fingerprint independent of shifted line numbers.
pub fn finding_fingerprint(rule_id: &str, rel_file_path: &str, snippet: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in [rule_id, "|", rel_file_path, "|", snippet.trim()] {
        for &b in part.as_bytes() {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{hash:016x}")
}

fn compute_fingerprint_multiset_delta(
    prev_fps: &HashMap<String, usize>,
    current: &[(String, String, &Issue)],
) -> (usize, usize, usize) {
    let mut remaining_prev = prev_fps.clone();
    let mut new_cnt = 0usize;
    let mut persistent_cnt = 0usize;

    for (fp, _, _) in current {
        if let Some(cnt) = remaining_prev.get_mut(fp) {
            if *cnt > 0 {
                *cnt -= 1;
                persistent_cnt += 1;
                continue;
            }
        }
        new_cnt += 1;
    }

    let resolved_cnt: usize = remaining_prev.values().sum();
    (new_cnt, resolved_cnt, persistent_cnt)
}

pub fn collect_git_context(dir: &Path) -> GitContext {
    let inside_git = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !inside_git {
        return GitContext::default();
    }

    let git_out = |args: &[&str]| -> Option<String> {
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
    };

    let branch = git_out(&["rev-parse", "--abbrev-ref", "HEAD"]);
    let commit = git_out(&["rev-parse", "--short=12", "HEAD"]);
    let dirty = git_out(&["status", "--porcelain"]).is_some();
    let remote = git_out(&["config", "--get", "remote.origin.url"]).map(|u| sanitize_git_url(&u));

    GitContext {
        branch,
        commit,
        dirty,
        remote,
    }
}

fn sanitize_git_url(url: &str) -> String {
    if let Some(scheme_pos) = url.find("://") {
        let after_scheme = &url[scheme_pos + 3..];
        if let Some(at_pos) = after_scheme.find('@') {
            return format!("{}{}", &url[..scheme_pos + 3], &after_scheme[at_pos + 1..]);
        }
    }
    url.to_string()
}

/// Converts current `SystemTime` into `(YYYY-MM-DDTHH:MM:SSZ, unix_seconds)` without extra dependencies.
fn utc_now_iso_and_unix() -> (String, i64) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let hour = sod / 3_600;
    let min = (sod % 3_600) / 60;
    let sec = sod % 60;

    // Howard Hinnant's Euclidean civil-from-days algorithm
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + i64::from(m <= 2);

    (
        format!("{year:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z"),
        secs,
    )
}

fn parse_source_label(s: &str) -> crate::model::RuleSource {
    use crate::model::RuleSource;
    match s {
        "CAST" => RuleSource::CastHighlight,
        "GSF" => RuleSource::GreenSoftwareFoundation,
        "RGESN-2024" => RuleSource::Rgesn2024,
        "GWF/WSG" => RuleSource::GreenWebFoundation,
        "GMT" => RuleSource::GreenMetricsTool,
        "AWS-SUS" => RuleSource::AwsSustainability,
        "Custom" => RuleSource::Custom,
        _ => RuleSource::Creedengo,
    }
}

fn parse_category_label(s: &str) -> crate::model::IssueCategory {
    use crate::model::IssueCategory;
    match s {
        "SQL / Data Access" => IssueCategory::DatabaseSql,
        "Memory / Leak" => IssueCategory::MemoryLeak,
        "Network / Payload" => IssueCategory::NetworkPayload,
        "Mobile / Battery" => IssueCategory::MobileBattery,
        "Web / Rendering" => IssueCategory::WebDomCss,
        "AI / ML Compute" => IssueCategory::AiCompute,
        "Cloud / Container" => IssueCategory::CloudContainer,
        "Reliability / Failure" => IssueCategory::ErrorHandling,
        _ => IssueCategory::AlgorithmCpu,
    }
}

fn parse_status_label(s: &str) -> crate::model::RuleStatus {
    crate::model::RuleStatus::parse_filter(s).unwrap_or(crate::model::RuleStatus::Approved)
}

fn parse_language_label(s: &str) -> crate::model::Language {
    use crate::model::Language;
    match s {
        "Java" => Language::Java,
        "Python" => Language::Python,
        "JavaScript" => Language::JavaScript,
        "TypeScript" => Language::TypeScript,
        "PHP" => Language::Php,
        "C#" => Language::CSharp,
        "Go" => Language::Go,
        "C" => Language::C,
        "C++" => Language::Cpp,
        "Ruby" => Language::Ruby,
        "Vue" => Language::Vue,
        "HTML" => Language::Html,
        "CSS" => Language::Css,
        "Swift" => Language::Swift,
        "XML / SVG" => Language::Xml,
        "Kotlin" => Language::Kotlin,
        "Dart / Flutter" => Language::Dart,
        "Kubernetes YAML" | "Kubernetes / CI YAML" => Language::Kubernetes,
        "Terraform / HCL" => Language::Terraform,
        "Rust" => Language::Rust,
        "SQL" => Language::Sql,
        "Dockerfile" => Language::Dockerfile,
        "Shell" => Language::Shell,
        _ => Language::Python,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{IssueCategory, Language, RuleSource, RuleStatus};

    fn sample_issue(rule_id: &str, file: &str, line: usize, snippet: &str) -> Issue {
        Issue {
            rule_id: rule_id.to_string(),
            creedengo_id: rule_id.to_string(),
            title: format!("Rule {rule_id}"),
            source: RuleSource::CastHighlight,
            category: IssueCategory::DatabaseSql,
            status: RuleStatus::Approved,
            severity: Severity::Major,
            language: Language::Sql,
            file: PathBuf::from(file),
            line,
            column: 1,
            end_column: 15,
            snippet: snippet.to_string(),
            message: "SQL issue".to_string(),
            impact: "Table scan".to_string(),
            recommendation: "Add WHERE".to_string(),
            remediation_cost: "10min".to_string(),
            remediation_minutes: 10,
            tags: vec!["sql".to_string()],
            pr_number: None,
            source_ref: "https://doc.casthighlight.com/greenpatterns/".to_string(),
        }
    }

    #[test]
    fn sqlite_records_scans_computes_deltas_stats_and_diffs() {
        let mut store = HistoryStore::open_in_memory().unwrap();
        let filter = FilterSnapshot::default();

        let report_v1 = ScanReport {
            coverage: Default::default(),
            version: "0.0.1".to_string(),
            root: PathBuf::from("proj"),
            files_scanned: 4,
            lines_scanned: 120,
            duration_ms: 5,
            eco_score: 72.0,
            eco_grade: "C".to_string(),
            total_remediation_minutes: 20,
            issues: vec![
                sample_issue("CAST-06", "proj/a.sql", 10, "UPDATE a SET x = 1"),
                sample_issue("CAST-07", "proj/b.sql", 20, "WHERE x != 1"),
            ],
        };
        let out1 = store.record_scan(&report_v1, &filter).unwrap();
        assert!(out1.delta.is_none());

        // Scan 2: CAST-06 moved line, CAST-07 resolved, GCI74 introduced
        let mut gci74 = sample_issue("GCI74", "proj/c.sql", 5, "list cols");
        gci74.source = RuleSource::Creedengo;
        gci74.severity = Severity::Minor;
        let report_v2 = ScanReport {
            coverage: Default::default(),
            version: "0.0.1".to_string(),
            root: PathBuf::from("proj"),
            files_scanned: 4,
            lines_scanned: 125,
            duration_ms: 4,
            eco_score: 85.0,
            eco_grade: "B".to_string(),
            total_remediation_minutes: 15,
            issues: vec![
                sample_issue("CAST-06", "proj/a.sql", 14, "UPDATE a SET x = 1"),
                gci74,
            ],
        };
        let out2 = store.record_scan(&report_v2, &filter).unwrap();
        let delta = out2.delta.unwrap();
        assert_eq!(delta.previous_scan_id, out1.scan_id);
        assert_eq!(delta.score_delta, 13.0);
        assert_eq!(delta.new_findings, 1);
        assert_eq!(delta.resolved_findings, 1);
        assert_eq!(delta.persistent_findings, 1);

        let stats = store.compute_stats(None, None).unwrap();
        assert_eq!(stats.total_scans, 2);
        assert_eq!(stats.projects_tracked, 1);
        assert_eq!(stats.best_score, Some(85.0));
        assert_eq!(stats.earliest_score, Some(72.0));
        assert_eq!(stats.score_trend, vec![72.0, 85.0]);

        let diff = store.diff_scans(None, None, None).unwrap().unwrap();
        assert_eq!(diff.persistent_count, 1);
        assert_eq!(diff.new_findings.len(), 1);
        assert_eq!(diff.new_findings[0].rule_id, "GCI74");
        assert_eq!(diff.resolved_findings.len(), 1);
        assert_eq!(diff.resolved_findings[0].rule_id, "CAST-07");

        // Reconstruct stored ScanReport from DB
        let (_, reloaded) = store
            .load_scan_report(&out2.scan_id.to_string())
            .unwrap()
            .unwrap();
        assert_eq!(reloaded.issues.len(), 2);
        assert_eq!(reloaded.eco_score, 85.0);
        assert_eq!(reloaded.issues[0].category, IssueCategory::DatabaseSql);
    }

    #[test]
    fn clear_history_keeps_requested_recent_scans() {
        let mut store = HistoryStore::open_in_memory().unwrap();
        let filter = FilterSnapshot::default();
        for score in [60.0, 70.0, 80.0] {
            let r = ScanReport {
                coverage: Default::default(),
                version: "0.0.1".to_string(),
                root: PathBuf::from("proj"),
                files_scanned: 1,
                lines_scanned: 10,
                duration_ms: 1,
                eco_score: score,
                eco_grade: "B".to_string(),
                total_remediation_minutes: 0,
                issues: Vec::new(),
            };
            store.record_scan(&r, &filter).unwrap();
        }
        let removed = store.clear_history(None, Some(1)).unwrap();
        assert_eq!(removed, 2);
        let remaining = store.list_scans(None, 10).unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].eco_score, 80.0);
    }

    #[test]
    fn cache_stats_prune_and_benchmark_roundtrip() {
        let mut store = HistoryStore::open_in_memory().unwrap();
        let tmp = tempfile::TempDir::new().unwrap();
        let live_file = tmp.path().join("live.py");
        fs::write(&live_file, "x = 1\n").unwrap();
        let root_str = resolve_canonical_root(tmp.path()).display().to_string();

        let entries = vec![
            CachedFileEntry {
                rel_path: "live.py".to_string(),
                file_size: 6,
                mtime_nanos: 1,
                content_sha256: "abc".to_string(),
                lines_scanned: 1,
                issues_json: "[]".to_string(),
                call_summary_json: "{}".to_string(),
                dead_code_summary_json: "{}".to_string(),
            },
            CachedFileEntry {
                rel_path: "deleted.py".to_string(),
                file_size: 10,
                mtime_nanos: 1,
                content_sha256: "def".to_string(),
                lines_scanned: 2,
                issues_json: "[]".to_string(),
                call_summary_json: "{}".to_string(),
                dead_code_summary_json: "{}".to_string(),
            },
        ];
        store
            .upsert_project_cache(&root_str, "filterhash", &entries)
            .unwrap();

        let stats = store.cache_stats(None).unwrap();
        assert_eq!(stats.total_entries, 2);
        assert_eq!(stats.distinct_projects, 1);

        let prune = store.prune_file_cache(None, None, true).unwrap();
        assert_eq!(prune.removed_missing_files, 1);
        assert_eq!(prune.remaining_entries, 1);

        let run = BenchmarkRunRecord {
            git_commit: None,
            id: 0,
            command_line: "echo ok".to_string(),
            command_hash: "hash1".to_string(),
            working_dir: root_str,
            executed_at: "2026-01-01T00:00:00Z".to_string(),
            executed_at_unix: 1_767_225_600,
            iterations: 2,
            warmup_runs: 1,
            exit_code: 0,
            wall_ms_mean: 12.5,
            wall_ms_min: 10.0,
            wall_ms_max: 15.0,
            cpu_time_ms_mean: 4.0,
            avg_cpu_percent: 32.0,
            peak_rss_kb: 2048,
            est_energy_mwh: 0.08,
            est_co2_mg: 0.03,
            cloud_profile: "onprem".to_string(),
            grid_intensity: 445.0,
        };
        let row_id = store.record_benchmark_run(&run).unwrap();
        assert!(row_id > 0);
        let latest = store
            .latest_benchmark_for_command("hash1")
            .unwrap()
            .unwrap();
        assert_eq!(latest.command_line, "echo ok");
        assert_eq!(latest.peak_rss_kb, 2048);

        let h_prune = store.prune_history(None, None, Some(30), true).unwrap();
        assert_eq!(h_prune.deleted_scans, 0);
    }
}
