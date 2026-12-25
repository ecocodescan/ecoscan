//! Core domain types for Ecoscan sustainability static analysis.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::{Path, PathBuf};

/// Supported programming languages, markup, SQL, and infrastructure formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Java,
    Python,
    JavaScript,
    TypeScript,
    Php,
    CSharp,
    Go,
    C,
    Cpp,
    Ruby,
    Html,
    Css,
    Swift,
    Xml,
    Kotlin,
    Dart,
    Kubernetes,
    Terraform,
    Rust,
    Sql,
    Dockerfile,
    Vue,
    Shell,
}

impl Language {
    /// Ordered slice of all supported languages and ecosystems.
    pub const ALL: &'static [Language] = &[
        Language::Java,
        Language::Python,
        Language::JavaScript,
        Language::TypeScript,
        Language::Php,
        Language::CSharp,
        Language::Go,
        Language::C,
        Language::Cpp,
        Language::Ruby,
        Language::Html,
        Language::Css,
        Language::Swift,
        Language::Xml,
        Language::Kotlin,
        Language::Dart,
        Language::Kubernetes,
        Language::Terraform,
        Language::Rust,
        Language::Sql,
        Language::Dockerfile,
        Language::Vue,
        Language::Shell,
    ];

    /// Human-friendly display label.
    pub fn display_name(self) -> &'static str {
        match self {
            Language::Java => "Java",
            Language::Python => "Python",
            Language::JavaScript => "JavaScript",
            Language::TypeScript => "TypeScript",
            Language::Php => "PHP",
            Language::CSharp => "C#",
            Language::Go => "Go",
            Language::C => "C",
            Language::Cpp => "C++",
            Language::Ruby => "Ruby",
            Language::Html => "HTML",
            Language::Css => "CSS",
            Language::Swift => "Swift",
            Language::Xml => "XML / SVG",
            Language::Kotlin => "Kotlin",
            Language::Dart => "Dart / Flutter",
            Language::Kubernetes => "Kubernetes / CI YAML",
            Language::Terraform => "Terraform / HCL",
            Language::Rust => "Rust",
            Language::Sql => "SQL",
            Language::Dockerfile => "Dockerfile",
            Language::Vue => "Vue",
            Language::Shell => "Shell",
        }
    }

    /// Lowercase identifier slug used in CLI filters and machine-readable outputs.
    pub fn slug(self) -> &'static str {
        match self {
            Language::Java => "java",
            Language::Python => "python",
            Language::JavaScript => "javascript",
            Language::TypeScript => "typescript",
            Language::Php => "php",
            Language::CSharp => "csharp",
            Language::Go => "go",
            Language::C => "c",
            Language::Cpp => "cpp",
            Language::Ruby => "ruby",
            Language::Html => "html",
            Language::Css => "css",
            Language::Swift => "swift",
            Language::Xml => "xml",
            Language::Kotlin => "kotlin",
            Language::Dart => "dart",
            Language::Kubernetes => "kubernetes",
            Language::Terraform => "terraform",
            Language::Rust => "rust",
            Language::Sql => "sql",
            Language::Dockerfile => "dockerfile",
            Language::Vue => "vue",
            Language::Shell => "shell",
        }
    }

    /// File extensions or filenames matched for this language.
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Language::Java => &[".java"],
            Language::Python => &[".py", ".pyw"],
            Language::JavaScript => &[".js", ".jsx", ".mjs", ".cjs", "package.json"],
            Language::TypeScript => &[".ts", ".tsx", ".mts", ".cts"],
            Language::Php => &[".php", ".phtml"],
            Language::CSharp => &[".cs"],
            Language::Go => &[".go"],
            Language::C => &[".c", ".h"],
            Language::Cpp => &[".cpp", ".cc", ".cxx", ".hpp", ".hxx"],
            Language::Ruby => &[".rb", ".rake", "Gemfile"],
            Language::Html => &[".html", ".htm"],
            Language::Css => &[".css", ".scss"],
            Language::Swift => &[".swift"],
            Language::Xml => &[".xml", ".svg"],
            Language::Kotlin => &[".kt", ".kts"],
            Language::Dart => &[".dart"],
            Language::Kubernetes => &[".yaml", ".yml"],
            Language::Terraform => &[".tf", ".tfvars"],
            Language::Rust => &[".rs"],
            Language::Sql => &[".sql"],
            Language::Dockerfile => &[
                "Dockerfile",
                "*.dockerfile",
                "Containerfile",
                "*.Containerfile",
                "Containerfile.*",
            ],
            Language::Vue => &[".vue"],
            Language::Shell => &[".sh", ".bash", ".zsh"],
        }
    }

    /// Parses a CLI or config language filter token.
    pub fn parse_filter(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "java" => Some(Language::Java),
            "py" | "python" => Some(Language::Python),
            "js" | "javascript" | "jsx" => Some(Language::JavaScript),
            "ts" | "typescript" | "tsx" => Some(Language::TypeScript),
            "php" => Some(Language::Php),
            "cs" | "csharp" | "c#" => Some(Language::CSharp),
            "go" | "golang" => Some(Language::Go),
            "c" => Some(Language::C),
            "cpp" | "c++" | "cc" | "cxx" => Some(Language::Cpp),
            "rb" | "ruby" => Some(Language::Ruby),
            "html" | "htm" => Some(Language::Html),
            "css" | "scss" => Some(Language::Css),
            "swift" | "ios" => Some(Language::Swift),
            "xml" | "svg" | "android-xml" => Some(Language::Xml),
            "kt" | "kts" | "kotlin" => Some(Language::Kotlin),
            "dart" | "flutter" => Some(Language::Dart),
            "k8s" | "kubernetes" | "yaml" | "yml" | "helm" | "ci" => Some(Language::Kubernetes),
            "tf" | "terraform" | "opentofu" | "hcl" | "iac" => Some(Language::Terraform),
            "rs" | "rust" => Some(Language::Rust),
            "sql" | "plsql" | "tsql" => Some(Language::Sql),
            "docker" | "dockerfile" | "containerfile" => Some(Language::Dockerfile),
            "vue" => Some(Language::Vue),
            "sh" | "bash" | "zsh" | "shell" => Some(Language::Shell),
            _ => None,
        }
    }

    /// Infers the language from a file path.
    pub fn from_path(path: &Path) -> Option<Self> {
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_ascii_lowercase())?;

        if file_name == "package.json" {
            return Some(Language::JavaScript);
        }
        if file_name == "gemfile" || file_name == "rakefile" {
            return Some(Language::Ruby);
        }
        if file_name == "containerfile"
            || file_name.ends_with(".containerfile")
            || file_name == "dockerfile"
            || file_name.ends_with(".dockerfile")
        {
            return Some(Language::Dockerfile);
        }
        if let Some(suffix) = file_name
            .strip_prefix("dockerfile.")
            .or_else(|| file_name.strip_prefix("containerfile."))
        {
            let not_code_ext = !matches!(
                suffix,
                "rs" | "py"
                    | "js"
                    | "ts"
                    | "java"
                    | "php"
                    | "cs"
                    | "go"
                    | "c"
                    | "cpp"
                    | "rb"
                    | "dart"
                    | "tf"
                    | "kt"
                    | "swift"
                    | "sql"
                    | "sh"
                    | "bash"
                    | "md"
                    | "toml"
                    | "json"
                    | "yaml"
                    | "yml"
                    | "txt"
                    | "vue"
                    | "html"
                    | "css"
            );
            if not_code_ext {
                return Some(Language::Dockerfile);
            }
        }

        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())?;

        match ext.as_str() {
            "java" => Some(Language::Java),
            "py" | "pyw" => Some(Language::Python),
            "js" | "jsx" | "mjs" | "cjs" => Some(Language::JavaScript),
            "ts" | "tsx" | "mts" | "cts" => Some(Language::TypeScript),
            "php" | "phtml" => Some(Language::Php),
            "cs" => Some(Language::CSharp),
            "go" => Some(Language::Go),
            "c" | "h" => Some(Language::C),
            "cpp" | "cc" | "cxx" | "hpp" | "hxx" => Some(Language::Cpp),
            "rb" | "rake" => Some(Language::Ruby),
            "html" | "htm" => Some(Language::Html),
            "css" | "scss" => Some(Language::Css),
            "swift" => Some(Language::Swift),
            "xml" | "svg" => Some(Language::Xml),
            "kt" | "kts" => Some(Language::Kotlin),
            "dart" if !file_name.ends_with(".g.dart") && !file_name.ends_with(".freezed.dart") => {
                Some(Language::Dart)
            }
            "yaml" | "yml" => Some(Language::Kubernetes),
            "tf" | "tfvars" => Some(Language::Terraform),
            "rs" => Some(Language::Rust),
            "sql" => Some(Language::Sql),
            "dockerfile" => Some(Language::Dockerfile),
            "vue" => Some(Language::Vue),
            "sh" | "bash" | "zsh" => Some(Language::Shell),
            _ => None,
        }
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

/// Rule maturity / lifecycle stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuleStatus {
    Approved,
    InProgress,
    OpenPr,
    Deprecated,
}

impl RuleStatus {
    pub fn label(self) -> &'static str {
        match self {
            RuleStatus::Approved => "APPROVED",
            RuleStatus::InProgress => "IN-PROGRESS",
            RuleStatus::OpenPr => "OPEN-PR",
            RuleStatus::Deprecated => "DEPRECATED",
        }
    }

    pub fn parse_filter(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "approved" | "ready" => Some(RuleStatus::Approved),
            "in-progress" | "in_progress" | "inprogress" | "wip" => Some(RuleStatus::InProgress),
            "open-pr" | "open_pr" | "openpr" | "pr" => Some(RuleStatus::OpenPr),
            "deprecated" => Some(RuleStatus::Deprecated),
            _ => None,
        }
    }
}

impl fmt::Display for RuleStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Originating green-software standard or framework.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuleSource {
    Creedengo,
    CastHighlight,
    GreenSoftwareFoundation,
    Rgesn2024,
    GreenWebFoundation,
    GreenMetricsTool,
    AwsSustainability,
    Custom,
}

impl RuleSource {
    pub fn label(self) -> &'static str {
        match self {
            RuleSource::Creedengo => "Creedengo / ecoCode",
            RuleSource::CastHighlight => "CAST Highlight",
            RuleSource::GreenSoftwareFoundation => "Green Software Foundation",
            RuleSource::Rgesn2024 => "RGESN 2024",
            RuleSource::GreenWebFoundation => "Green Web Foundation / WSG / GR491",
            RuleSource::GreenMetricsTool => "Green Metrics Tool",
            RuleSource::AwsSustainability => "AWS Well-Architected Sustainability",
            RuleSource::Custom => "Custom",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            RuleSource::Creedengo => "Creedengo",
            RuleSource::CastHighlight => "CAST",
            RuleSource::GreenSoftwareFoundation => "GSF",
            RuleSource::Rgesn2024 => "RGESN-2024",
            RuleSource::GreenWebFoundation => "GWF/WSG",
            RuleSource::GreenMetricsTool => "GMT",
            RuleSource::AwsSustainability => "AWS-SUS",
            RuleSource::Custom => "Custom",
        }
    }

    pub fn parse_filter(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "creedengo" | "ecocode" | "gci" => Some(RuleSource::Creedengo),
            "cast" | "casthighlight" | "cast-highlight" => Some(RuleSource::CastHighlight),
            "gsf" | "greensoftware" | "green-software-foundation" => {
                Some(RuleSource::GreenSoftwareFoundation)
            }
            "rgesn" | "rgesn2024" | "rgesn-2024" => Some(RuleSource::Rgesn2024),
            "gwf" | "wsg" | "green-web-foundation" | "greenweb" | "gr491" | "cnumr" => {
                Some(RuleSource::GreenWebFoundation)
            }
            "gmt" | "green-metrics-tool" => Some(RuleSource::GreenMetricsTool),
            "aws" | "aws-sus" | "aws-sustainability" | "checkov" => {
                Some(RuleSource::AwsSustainability)
            }
            "custom" => Some(RuleSource::Custom),
            _ => None,
        }
    }
}

impl fmt::Display for RuleSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Sustainability issue classification displayed as Issue Type in CLI and HTML reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IssueCategory {
    AlgorithmCpu,
    DatabaseSql,
    MemoryLeak,
    NetworkPayload,
    MobileBattery,
    WebDomCss,
    AiCompute,
    CloudContainer,
    ErrorHandling,
}

impl IssueCategory {
    pub fn label(self) -> &'static str {
        match self {
            IssueCategory::AlgorithmCpu => "CPU / Algorithm",
            IssueCategory::DatabaseSql => "SQL / Data Access",
            IssueCategory::MemoryLeak => "Memory / Leak",
            IssueCategory::NetworkPayload => "Network / Payload",
            IssueCategory::MobileBattery => "Mobile / Battery",
            IssueCategory::WebDomCss => "Web / Rendering",
            IssueCategory::AiCompute => "AI / ML Compute",
            IssueCategory::CloudContainer => "Cloud / Container",
            IssueCategory::ErrorHandling => "Reliability / Failure",
        }
    }

    pub fn parse_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "cpu" | "algorithm" | "performance" | "algorithm-cpu" => {
                Some(IssueCategory::AlgorithmCpu)
            }
            "sql" | "db" | "database" | "database-sql" => Some(IssueCategory::DatabaseSql),
            "memory" | "leak" | "memory-leak" => Some(IssueCategory::MemoryLeak),
            "network" | "payload" | "bandwidth" | "network-payload" => {
                Some(IssueCategory::NetworkPayload)
            }
            "mobile" | "battery" | "android" | "ios" | "mobile-battery" => {
                Some(IssueCategory::MobileBattery)
            }
            "web" | "dom" | "css" | "html" | "frontend" | "web-dom" | "web-dom-css" => {
                Some(IssueCategory::WebDomCss)
            }
            "ai" | "ml" | "compute" | "ai-compute" => Some(IssueCategory::AiCompute),
            "cloud" | "container" | "iac" | "docker" | "kubernetes" | "cloud-container" => {
                Some(IssueCategory::CloudContainer)
            }
            "error" | "failure" | "reliability" | "error-handling" => {
                Some(IssueCategory::ErrorHandling)
            }
            _ => None,
        }
    }
}

impl fmt::Display for IssueCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Severity level aligned with Creedengo / SonarQube / CAST classifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Minor,
    Major,
    Critical,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Critical => "CRITICAL",
            Severity::Major => "MAJOR",
            Severity::Minor => "MINOR",
            Severity::Info => "INFO",
        }
    }

    /// Maps Ecoscan severities onto enterprise Quality Gate tiers (Critical / High / Medium / Low).
    pub fn enterprise_label(self) -> &'static str {
        match self {
            Severity::Critical => "CRITICAL",
            Severity::Major => "HIGH",
            Severity::Minor => "MEDIUM",
            Severity::Info => "LOW",
        }
    }

    pub fn sarif_level(self) -> &'static str {
        match self {
            Severity::Critical | Severity::Major => "error",
            Severity::Minor => "warning",
            Severity::Info => "note",
        }
    }

    pub fn penalty_weight(self) -> f64 {
        match self {
            Severity::Critical => 10.0,
            Severity::Major => 5.0,
            Severity::Minor => 2.0,
            Severity::Info => 0.5,
        }
    }

    pub fn parse_filter(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "info" => Some(Severity::Info),
            "minor" | "low" => Some(Severity::Minor),
            "major" | "medium" | "high" => Some(Severity::Major),
            "critical" | "blocker" => Some(Severity::Critical),
            _ => None,
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Static metadata entry in the built-in sustainability rule book.
#[derive(Debug, Clone, Serialize)]
pub struct RuleMetadata {
    pub id: &'static str,
    pub creedengo_id: &'static str,
    pub title: &'static str,
    pub source: RuleSource,
    pub category: IssueCategory,
    pub status: RuleStatus,
    pub severity: Severity,
    pub languages: &'static [Language],
    pub remediation_cost: &'static str,
    pub remediation_minutes: u32,
    pub tags: &'static [&'static str],
    pub impact: &'static str,
    pub recommendation: &'static str,
    pub source_ref: &'static str,
    pub pr_number: Option<u32>,
}

/// User-defined custom rule loaded via `.ecoscan.toml`, `--rule file.toml`, or inline `--rule`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomRuleSpec {
    pub id: String,
    pub title: String,
    #[serde(default = "default_custom_severity")]
    pub severity: Severity,
    #[serde(default = "default_custom_category")]
    pub category: IssueCategory,
    #[serde(default)]
    pub languages: Vec<Language>,
    pub pattern: String,
    #[serde(default = "default_custom_impact")]
    pub impact: String,
    pub recommendation: String,
    #[serde(default = "default_custom_cost")]
    pub remediation_cost: String,
    #[serde(default = "default_custom_minutes")]
    pub remediation_minutes: u32,
    #[serde(default)]
    pub tags: Vec<String>,
}

fn default_custom_severity() -> Severity {
    Severity::Minor
}

fn default_custom_category() -> IssueCategory {
    IssueCategory::AlgorithmCpu
}

fn default_custom_impact() -> String {
    "Custom sustainability policy violation detected.".to_string()
}

fn default_custom_cost() -> String {
    "10min".to_string()
}

fn default_custom_minutes() -> u32 {
    10
}

/// Concrete rule violation detected in a scanned file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Issue {
    pub rule_id: String,
    pub creedengo_id: String,
    pub title: String,
    pub source: RuleSource,
    pub category: IssueCategory,
    pub status: RuleStatus,
    pub severity: Severity,
    pub language: Language,
    pub file: PathBuf,
    pub line: usize,
    pub column: usize,
    pub end_column: usize,
    pub snippet: String,
    pub message: String,
    pub impact: String,
    pub recommendation: String,
    pub remediation_cost: String,
    pub remediation_minutes: u32,
    pub tags: Vec<String>,
    pub pr_number: Option<u32>,
    pub source_ref: String,
}

impl Issue {
    /// Human-readable Issue Type cell for terminal and HTML tables.
    pub fn issue_type_label(&self) -> String {
        format!("{} · {}", self.severity.label(), self.category.label())
    }
}

/// Normalized Eco-Score constants (ISO/IEC 25010 SQALE Debt + Weighted Penalty Density).
pub const ECO_SCORE_DENSITY_WEIGHT: f64 = 0.70;
pub const ECO_SCORE_DEBT_WEIGHT: f64 = 0.30;
pub const ECO_DENSITY_DECAY_K: f64 = 0.115;
pub const ECO_DEBT_DECAY_K: f64 = 4.0;
pub const ECO_PILLAR_DECAY_K: f64 = 0.18;
pub const SQALE_DEV_MINUTES_PER_LOC: f64 = 30.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EcoPillarScore {
    pub name: String,
    pub score: f64,
    pub penalty_points: f64,
    pub issues_count: usize,
    pub remediation_minutes: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EcoScoreBreakdown {
    pub score: f64,
    pub grade: String,
    pub penalty_points: f64,
    pub surface_units: f64,
    pub penalty_density: f64,
    pub density_subscore: f64,
    pub dev_baseline_minutes: f64,
    pub debt_ratio_pct: f64,
    pub sqale_rating: String,
    pub debt_subscore: f64,
    pub pillars: Vec<EcoPillarScore>,
}

/// Counts only paths visible after ignore, exclusion and language filters.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Coverage {
    #[serde(default)]
    pub components: Vec<crate::components::Summary>,
    pub discovered: usize,
    pub unsupported: usize,
    pub oversized: usize,
    pub unreadable: usize,
    pub binary: usize,
    pub percent: f64,
    pub scope: String,
}

/// Aggregated report produced by a complete scan.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanReport {
    #[serde(default)]
    pub coverage: Coverage,
    pub version: String,
    pub root: PathBuf,
    pub files_scanned: usize,
    pub lines_scanned: usize,
    pub duration_ms: u64,
    pub eco_score: f64,
    pub eco_grade: String,
    pub total_remediation_minutes: u32,
    pub issues: Vec<Issue>,
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn grade_from_eco_score(score: f64) -> &'static str {
    if score >= 95.0 {
        "A+"
    } else if score >= 85.0 {
        "A"
    } else if score >= 75.0 {
        "B"
    } else if score >= 60.0 {
        "C"
    } else if score >= 40.0 {
        "D"
    } else {
        "F"
    }
}

fn sqale_rating_from_edr_pct(edr_pct: f64) -> &'static str {
    if edr_pct <= 5.0 {
        "A"
    } else if edr_pct <= 10.0 {
        "B"
    } else if edr_pct <= 20.0 {
        "C"
    } else if edr_pct <= 50.0 {
        "D"
    } else {
        "E"
    }
}

impl ScanReport {
    /// Computes normalized 0–100 Eco-Health score and letter grade from scan findings.
    pub fn compute_eco_score(files_scanned: usize, issues: &[Issue]) -> (f64, String) {
        let breakdown = Self::compute_eco_score_with_lines(
            files_scanned,
            files_scanned.saturating_mul(50),
            issues,
        );
        (breakdown.score, breakdown.grade)
    }

    /// Computes full industry-standard Eco-Score methodology breakdown combining weighted
    /// severity density and ISO/IEC 25010 SQALE technical debt ratio across domain pillars.
    pub fn compute_eco_score_with_lines(
        files_scanned: usize,
        lines_scanned: usize,
        issues: &[Issue],
    ) -> EcoScoreBreakdown {
        let effective_lines = if lines_scanned == 0 {
            files_scanned.saturating_mul(50)
        } else {
            lines_scanned
        };
        let surface_units = if files_scanned == 0 {
            1.0
        } else {
            (0.6 * (files_scanned as f64) + 0.4 * ((effective_lines as f64) / 100.0)).max(1.0)
        };
        let dev_baseline_minutes = ((effective_lines as f64) * SQALE_DEV_MINUTES_PER_LOC)
            .max((files_scanned as f64) * 120.0)
            .max(300.0);

        let mut compute_stats = (0.0f64, 0usize, 0u32);
        let mut data_stats = (0.0f64, 0usize, 0u32);
        let mut net_stats = (0.0f64, 0usize, 0u32);
        let mut infra_stats = (0.0f64, 0usize, 0u32);

        let mut total_penalty = 0.0f64;
        let mut total_rem_mins = 0u32;

        for issue in issues {
            let w = issue.severity.penalty_weight();
            total_penalty += w;
            total_rem_mins = total_rem_mins.saturating_add(issue.remediation_minutes);

            let bucket = match issue.category {
                IssueCategory::AlgorithmCpu
                | IssueCategory::ErrorHandling
                | IssueCategory::AiCompute => &mut compute_stats,
                IssueCategory::DatabaseSql | IssueCategory::MemoryLeak => &mut data_stats,
                IssueCategory::NetworkPayload | IssueCategory::WebDomCss => &mut net_stats,
                IssueCategory::CloudContainer | IssueCategory::MobileBattery => &mut infra_stats,
            };
            bucket.0 += w;
            bucket.1 += 1;
            bucket.2 = bucket.2.saturating_add(issue.remediation_minutes);
        }

        let make_pillar = |name: &str, stats: (f64, usize, u32)| -> EcoPillarScore {
            let p_score = if files_scanned == 0 || stats.1 == 0 {
                100.0
            } else {
                round1(
                    (100.0 * (-ECO_PILLAR_DECAY_K * (stats.0 / surface_units)).exp())
                        .clamp(0.0, 100.0),
                )
            };
            EcoPillarScore {
                name: name.to_string(),
                score: p_score,
                penalty_points: round1(stats.0),
                issues_count: stats.1,
                remediation_minutes: stats.2,
            }
        };

        let pillars = vec![
            make_pillar("Compute & AI", compute_stats),
            make_pillar("Data & Memory", data_stats),
            make_pillar("Web & Network", net_stats),
            make_pillar("Cloud & Mobile", infra_stats),
        ];

        if files_scanned == 0 || issues.is_empty() {
            return EcoScoreBreakdown {
                score: if files_scanned == 0 { 0.0 } else { 100.0 },
                grade: if files_scanned == 0 {
                    "Not analyzed"
                } else {
                    "A+"
                }
                .to_string(),
                penalty_points: 0.0,
                surface_units: round2(surface_units),
                penalty_density: 0.0,
                density_subscore: 100.0,
                dev_baseline_minutes: round1(dev_baseline_minutes),
                debt_ratio_pct: 0.0,
                sqale_rating: "A".to_string(),
                debt_subscore: 100.0,
                pillars,
            };
        }

        let penalty_density = total_penalty / surface_units;
        let density_raw =
            (100.0 * (-ECO_DENSITY_DECAY_K * penalty_density).exp()).clamp(0.0, 100.0);

        let debt_ratio = (total_rem_mins as f64) / dev_baseline_minutes;
        let debt_ratio_pct = round2(debt_ratio * 100.0);
        let sqale_rating = sqale_rating_from_edr_pct(debt_ratio_pct).to_string();
        let debt_raw = (100.0 * (-ECO_DEBT_DECAY_K * debt_ratio).exp()).clamp(0.0, 100.0);

        let composite = (ECO_SCORE_DENSITY_WEIGHT * density_raw + ECO_SCORE_DEBT_WEIGHT * debt_raw)
            .clamp(0.0, 100.0);
        let score = round1(composite);

        EcoScoreBreakdown {
            score,
            grade: grade_from_eco_score(score).to_string(),
            penalty_points: round1(total_penalty),
            surface_units: round2(surface_units),
            penalty_density: round2(penalty_density),
            density_subscore: round1(density_raw),
            dev_baseline_minutes: round1(dev_baseline_minutes),
            debt_ratio_pct,
            sqale_rating,
            debt_subscore: round1(debt_raw),
            pillars,
        }
    }

    /// Computes full Eco-Score methodology breakdown from this report's scanned volume & issues.
    pub fn eco_score_breakdown(&self) -> EcoScoreBreakdown {
        Self::compute_eco_score_with_lines(self.files_scanned, self.lines_scanned, &self.issues)
    }
}

/// Organization and team attribution for company-wide sustainability dashboards.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct OrgMetadata {
    pub org: Option<String>,
    pub team: Option<String>,
    pub service: Option<String>,
    pub environment: Option<String>,
}

/// Repository structure discovered across build files and workspace manifests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum RepoTopology {
    #[default]
    SingleRepo,
    Monorepo,
    PolyglotMultiModule,
}

impl RepoTopology {
    pub fn label(self) -> &'static str {
        match self {
            RepoTopology::SingleRepo => "Single Repo",
            RepoTopology::Monorepo => "Monorepo",
            RepoTopology::PolyglotMultiModule => "Polyglot Multi-Module",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            RepoTopology::SingleRepo => "single-repo",
            RepoTopology::Monorepo => "monorepo",
            RepoTopology::PolyglotMultiModule => "polyglot-multi-module",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspacePackage {
    pub name: String,
    pub path: String,
    pub build_system: String,
    pub frameworks: Vec<String>,
}

/// Complete technology stack & repository profile identified by `project.rs`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectProfile {
    pub project_name: String,
    pub repo_name: Option<String>,
    pub git_branch: Option<String>,
    pub git_commit: Option<String>,
    pub git_dirty: bool,
    pub detected_files_count: usize,
    pub topology: RepoTopology,
    pub project_type: String,
    pub languages: Vec<String>,
    pub build_systems: Vec<String>,
    pub frameworks: Vec<String>,
    pub workspace_packages: Vec<WorkspacePackage>,
}

/// Enterprise CI/CD quality gate and Sustainability SLO thresholds.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct QualityGatePolicy {
    #[serde(default)]
    pub min_coverage: Option<f64>,
    pub max_critical: Option<usize>,
    /// Maximum allowed High (`Major`) findings.
    pub max_high: Option<usize>,
    /// Maximum allowed Medium (`Minor`) findings.
    pub max_medium: Option<usize>,
    /// Maximum allowed Low (`Info`) findings.
    pub max_low: Option<usize>,
    pub max_total: Option<usize>,
    /// Fail if ANY single rule ID fires more than this many times.
    pub max_per_rule: Option<usize>,
    /// Explicit per-rule violation caps (e.g. `{"CAST-06": 0, "GCI74": 2}`).
    pub rule_limits: std::collections::BTreeMap<String, usize>,
    /// Minimum Eco-Health Score SLO (0..100).
    pub min_eco_score: Option<f64>,
    /// Maximum allowed Software Carbon Intensity SLO (gCO2eq per 1,000 requests).
    pub max_sci_g_per_1k_req: Option<f64>,
    /// Fail if score drops or new issues are introduced vs prior scan / baseline.
    pub fail_on_regression: bool,
    /// Fail immediately if any finding meets/exceeds this severity (`--fail-on`).
    pub fail_on_severity: Option<Severity>,
}

impl QualityGatePolicy {
    pub fn is_active(&self) -> bool {
        self.min_coverage.is_some()
            || self.max_critical.is_some()
            || self.max_high.is_some()
            || self.max_medium.is_some()
            || self.max_low.is_some()
            || self.max_total.is_some()
            || self.max_per_rule.is_some()
            || !self.rule_limits.is_empty()
            || self.min_eco_score.is_some()
            || self.max_sci_g_per_1k_req.is_some()
            || self.fail_on_regression
            || self.fail_on_severity.is_some()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GateCheck {
    pub rule: String,
    pub threshold: String,
    pub actual: String,
    pub passed: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct QualityGateResult {
    pub configured: bool,
    pub passed: bool,
    pub checks: Vec<GateCheck>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaselineFile {
    #[serde(default)]
    pub scope_digest: Option<String>,
    pub version: String,
    pub eco_score: f64,
    pub total_issues: usize,
    pub fingerprints: Vec<String>,
}

/// Evaluates all quality gate severity caps, per-rule caps, SLO budgets, and regression gates.
pub fn evaluate_quality_gate(
    report: &ScanReport,
    policy: &QualityGatePolicy,
    sci_g_per_1k_req: Option<f64>,
    score_delta: Option<f64>,
    new_findings_count: Option<usize>,
) -> QualityGateResult {
    if !policy.is_active() {
        return QualityGateResult {
            configured: false,
            passed: true,
            checks: Vec::new(),
        };
    }

    let mut crit = 0usize;
    let mut high = 0usize;
    let mut med = 0usize;
    let mut low = 0usize;
    let mut per_rule: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();

    for issue in &report.issues {
        match issue.severity {
            Severity::Critical => crit += 1,
            Severity::Major => high += 1,
            Severity::Minor => med += 1,
            Severity::Info => low += 1,
        }
        *per_rule.entry(issue.rule_id.as_str()).or_insert(0) += 1;
    }

    let mut checks = Vec::new();
    if let Some(limit) = policy.min_coverage {
        checks.push(GateCheck {
            rule: "Minimum analysis coverage".into(),
            threshold: format!(">= {limit}%"),
            actual: format!("{:.2}%", report.coverage.percent),
            passed: report.coverage.percent >= limit,
        });
    }
    let push_cap = |checks: &mut Vec<GateCheck>, name: &str, max: Option<usize>, actual: usize| {
        if let Some(limit) = max {
            checks.push(GateCheck {
                rule: name.to_string(),
                threshold: format!("<= {limit}"),
                actual: actual.to_string(),
                passed: actual <= limit,
            });
        }
    };

    push_cap(
        &mut checks,
        "Max CRITICAL Issues",
        policy.max_critical,
        crit,
    );
    push_cap(
        &mut checks,
        "Max HIGH (Major) Issues",
        policy.max_high,
        high,
    );
    push_cap(
        &mut checks,
        "Max MEDIUM (Minor) Issues",
        policy.max_medium,
        med,
    );
    push_cap(&mut checks, "Max LOW (Info) Issues", policy.max_low, low);
    push_cap(
        &mut checks,
        "Max Total Issues",
        policy.max_total,
        report.issues.len(),
    );

    if let Some(cap) = policy.max_per_rule {
        let worst = per_rule.iter().max_by_key(|(_, &c)| c);
        let (worst_id, worst_cnt) = worst.map(|(k, &v)| (*k, v)).unwrap_or(("none", 0));
        checks.push(GateCheck {
            rule: format!("Max Violations Per Rule ({worst_id})"),
            threshold: format!("<= {cap}"),
            actual: worst_cnt.to_string(),
            passed: worst_cnt <= cap,
        });
    }

    for (rule_id, &cap) in &policy.rule_limits {
        let actual = per_rule.get(rule_id.as_str()).copied().unwrap_or(0);
        checks.push(GateCheck {
            rule: format!("Rule Limit ({rule_id})"),
            threshold: format!("<= {cap}"),
            actual: actual.to_string(),
            passed: actual <= cap,
        });
    }

    if let Some(min_score) = policy.min_eco_score {
        checks.push(GateCheck {
            rule: "Eco-Score SLO".to_string(),
            threshold: format!(">= {min_score:.1}"),
            actual: format!("{:.1}", report.eco_score),
            passed: report.eco_score >= min_score,
        });
    }

    if let Some(max_sci) = policy.max_sci_g_per_1k_req {
        let actual_sci = sci_g_per_1k_req.unwrap_or(0.0);
        checks.push(GateCheck {
            rule: "Carbon SCI SLO (gCO2eq/1k req)".to_string(),
            threshold: format!("<= {max_sci:.2}"),
            actual: if sci_g_per_1k_req.is_some() {
                format!("{actual_sci:.2}")
            } else {
                "unavailable".into()
            },
            // Allow only floating-point noise at an inclusive boundary.
            passed: sci_g_per_1k_req.is_some()
                && actual_sci.is_finite()
                && max_sci.is_finite()
                && max_sci >= 0.
                && actual_sci - max_sci <= 8. * f64::EPSILON * max_sci,
        });
    }

    if let Some(min_sev) = policy.fail_on_severity {
        let hit_cnt = report
            .issues
            .iter()
            .filter(|i| i.severity >= min_sev)
            .count();
        checks.push(GateCheck {
            rule: format!("Zero Issues >= {}", min_sev.enterprise_label()),
            threshold: "== 0".to_string(),
            actual: hit_cnt.to_string(),
            passed: hit_cnt == 0,
        });
    }

    if policy.fail_on_regression {
        let regressed_score = score_delta.map(|d| d < -0.05).unwrap_or(false);
        let new_cnt = new_findings_count.unwrap_or(0);
        let regressed = regressed_score || new_cnt > 0;
        let actual_msg = match (score_delta, new_findings_count) {
            (Some(d), Some(n)) => format!("score_delta={d:+.1}, new_findings={n}"),
            (_, Some(n)) => format!("new_findings={n}"),
            (Some(d), None) => format!("score_delta={d:+.1}"),
            (None, None) => "baseline/first scan".to_string(),
        };
        checks.push(GateCheck {
            rule: "No Sustainability Regression".to_string(),
            threshold: "0 new issues & score_delta >= 0".to_string(),
            actual: actual_msg,
            passed: !regressed,
        });
    }

    let passed = checks.iter().all(|c| c.passed);
    QualityGateResult {
        configured: true,
        passed,
        checks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_from_path_detects_all_ecosystems() {
        assert_eq!(
            Language::from_path(Path::new("App.java")),
            Some(Language::Java)
        );
        assert_eq!(
            Language::from_path(Path::new("schema.sql")),
            Some(Language::Sql)
        );
        assert_eq!(
            Language::from_path(Path::new("Dockerfile")),
            Some(Language::Dockerfile)
        );
        assert_eq!(
            Language::from_path(Path::new("Dockerfile.prod")),
            Some(Language::Dockerfile)
        );
        assert_eq!(
            Language::from_path(Path::new("deploy.sh")),
            Some(Language::Shell)
        );
        assert_eq!(
            Language::from_path(Path::new("package.json")),
            Some(Language::JavaScript)
        );
        assert_eq!(
            Language::from_path(Path::new("deploy.yaml")),
            Some(Language::Kubernetes)
        );
        assert_eq!(
            Language::from_path(Path::new("main.rs")),
            Some(Language::Rust)
        );
        assert_eq!(
            Language::from_path(Path::new("server.go")),
            Some(Language::Go)
        );
        assert_eq!(Language::from_path(Path::new("algo.c")), Some(Language::C));
        assert_eq!(
            Language::from_path(Path::new("engine.cpp")),
            Some(Language::Cpp)
        );
        assert_eq!(
            Language::from_path(Path::new("app.rb")),
            Some(Language::Ruby)
        );
        assert_eq!(
            Language::from_path(Path::new("infra.tf")),
            Some(Language::Terraform)
        );
        assert_eq!(
            Language::from_path(Path::new("widget.dart")),
            Some(Language::Dart)
        );
        assert_eq!(Language::from_path(Path::new("model.g.dart")), None);
        assert_eq!(Language::from_path(Path::new("README.md")), None);
    }

    #[test]
    fn eco_score_computes_clean_and_penalized_grades() {
        let (score, grade) = ScanReport::compute_eco_score(5, &[]);
        assert_eq!(score, 100.0);
        assert_eq!(grade, "A+");

        let clean = ScanReport::compute_eco_score_with_lines(10, 500, &[]);
        assert_eq!(clean.score, 100.0);
        assert_eq!(clean.sqale_rating, "A");
        assert_eq!(clean.pillars.len(), 4);
        assert!(clean.pillars.iter().all(|p| p.score == 100.0));
    }

    #[test]
    fn quality_gate_evaluates_severity_per_rule_slo_and_regression() {
        let report = ScanReport {
            coverage: Default::default(),
            version: "0.0.1".to_string(),
            root: PathBuf::from("."),
            files_scanned: 2,
            lines_scanned: 50,
            duration_ms: 1,
            eco_score: 70.0,
            eco_grade: "C".to_string(),
            total_remediation_minutes: 20,
            issues: vec![
                Issue {
                    rule_id: "CAST-06".to_string(),
                    creedengo_id: "CAST-06".to_string(),
                    title: "Missing WHERE".to_string(),
                    source: RuleSource::CastHighlight,
                    category: IssueCategory::DatabaseSql,
                    status: RuleStatus::Approved,
                    severity: Severity::Major,
                    language: Language::Sql,
                    file: PathBuf::from("a.sql"),
                    line: 1,
                    column: 1,
                    end_column: 10,
                    snippet: "UPDATE x SET y=1".to_string(),
                    message: "Missing WHERE".to_string(),
                    impact: "Scan".to_string(),
                    recommendation: "Add WHERE".to_string(),
                    remediation_cost: "10m".to_string(),
                    remediation_minutes: 10,
                    tags: vec![],
                    pr_number: None,
                    source_ref: String::new(),
                },
                Issue {
                    rule_id: "CAST-06".to_string(),
                    creedengo_id: "CAST-06".to_string(),
                    title: "Missing WHERE".to_string(),
                    source: RuleSource::CastHighlight,
                    category: IssueCategory::DatabaseSql,
                    status: RuleStatus::Approved,
                    severity: Severity::Major,
                    language: Language::Sql,
                    file: PathBuf::from("b.sql"),
                    line: 1,
                    column: 1,
                    end_column: 10,
                    snippet: "DELETE FROM z".to_string(),
                    message: "Missing WHERE".to_string(),
                    impact: "Scan".to_string(),
                    recommendation: "Add WHERE".to_string(),
                    remediation_cost: "10m".to_string(),
                    remediation_minutes: 10,
                    tags: vec![],
                    pr_number: None,
                    source_ref: String::new(),
                },
            ],
        };

        let policy = QualityGatePolicy {
            max_high: Some(1),
            max_per_rule: Some(1),
            min_eco_score: Some(80.0),
            fail_on_regression: true,
            ..Default::default()
        };
        let res = evaluate_quality_gate(&report, &policy, None, Some(-5.0), Some(1));
        assert!(!res.passed);
        assert_eq!(res.checks.len(), 4);
        assert!(res.checks.iter().all(|c| !c.passed));

        let bd = report.eco_score_breakdown();
        assert_eq!(bd.penalty_points, 10.0);
        assert!(bd.score < 100.0 && bd.score > 0.0);
        assert_eq!(bd.sqale_rating, "A");
        let data_pillar = bd
            .pillars
            .iter()
            .find(|p| p.name == "Data & Memory")
            .unwrap();
        assert!(data_pillar.score < 100.0);
        let compute_pillar = bd
            .pillars
            .iter()
            .find(|p| p.name == "Compute & AI")
            .unwrap();
        assert_eq!(compute_pillar.score, 100.0);
    }
}
