//! Configuration, ignore matching, and custom rule parsing for EcoScan.

use crate::model::{
    CustomRuleSpec, IssueCategory, Language, OrgMetadata, QualityGatePolicy, RuleMetadata,
    RuleSource, RuleStatus, Severity,
};
use anyhow::{Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Persistent carbon / cloud deployment modeling configuration in `.ecoscan.toml`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CarbonConfig {
    pub profile: Option<String>,
    pub instance: Option<String>,
    pub grid_intensity: Option<f64>,
    pub grid_json: Option<PathBuf>,
    pub pue: Option<f64>,
    pub monthly_requests: Option<f64>,
    pub monthly_payload_gb: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Policy {
    pub version: Option<String>,
    pub pack: Option<String>,
    pub minimum_score: Option<f64>,
    pub minimum_coverage: Option<f64>,
    pub maximum_critical: Option<usize>,
    pub maximum_major: Option<usize>,
    pub require_suppression_reason: bool,
    pub suppression_expiry_days: Option<u32>,
}
impl Policy {
    // Keep byte offsets and line numbers stable across every analysis pass.
    pub fn enforce_suppressions(&self, mut text: String) -> String {
        if !self.require_suppression_reason && self.suppression_expiry_days.is_none() {
            return text;
        }
        let mut offset = 0;
        let mut invalid = Vec::new();
        for line in text.split_inclusive('\n') {
            if !self.allows(line) {
                invalid.extend(
                    line.to_ascii_lowercase()
                        .match_indices("ecoscan-ignore")
                        .map(|(i, _)| offset + i),
                );
            }
            offset += line.len();
        }
        for pos in invalid {
            text.replace_range(pos..pos + "ecoscan-ignore".len(), "ecoscan-denied");
        }
        text
    }

    pub fn allows(&self, line: &str) -> bool {
        let lower = line.to_ascii_lowercase();
        let Some((_, tail)) = lower.split_once("ecoscan-ignore") else {
            return true;
        };
        if self.require_suppression_reason
            && !tail.split_once(" -- ").is_some_and(|(_, reason)| {
                !reason
                    .split("expires=")
                    .next()
                    .unwrap_or("")
                    .trim()
                    .is_empty()
            })
        {
            return false;
        }
        if let Some(days) = self.suppression_expiry_days {
            let Some((_, date)) = tail.split_once("expires=") else {
                return false;
            };
            let Some(end) = date
                .get(..10)
                .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
            else {
                return false;
            };
            let remaining = (end - chrono::Utc::now().date_naive()).num_days();
            return (0..=i64::from(days)).contains(&remaining);
        }
        true
    }
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RulePolicy {
    pub approved: Option<bool>,
    pub experimental: Option<bool>,
    pub require_suppression_reason: Option<bool>,
    pub suppression_expiry_days: Option<u32>,
}
/// Configuration file schema loaded from `.ecoscan.toml`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ConfigFile {
    pub rules: RulePolicy,
    pub components: crate::components::Map,
    pub policy: Policy,
    pub languages: Vec<String>,
    pub statuses: Vec<String>,
    pub sources: Vec<String>,
    pub min_severity: Option<String>,
    pub fail_on: Option<String>,
    pub include_deprecated: bool,
    pub include_rules: Vec<String>,
    pub exclude_rules: Vec<String>,
    pub ignore: Vec<String>,
    pub exclude_paths: Vec<String>,
    pub custom_rules: Vec<CustomRuleInput>,
    pub history_db: Option<String>,
    pub no_history: bool,
    pub organization: OrgMetadata,
    pub quality_gate: QualityGatePolicy,
    pub carbon: CarbonConfig,
}

/// Flexible custom rule definition parsed from TOML or JSON files.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomRuleInput {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub severity: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub languages: Vec<String>,
    pub pattern: String,
    #[serde(default)]
    pub impact: Option<String>,
    pub recommendation: String,
    #[serde(default)]
    pub remediation_cost: Option<String>,
    #[serde(default)]
    pub remediation_minutes: Option<u32>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct CustomRuleFileWrapper {
    #[serde(default)]
    custom_rules: Vec<CustomRuleInput>,
    #[serde(default)]
    rules: Vec<CustomRuleInput>,
}

/// Compiled custom rule ready for parallel scanning.
#[derive(Debug, Clone)]
pub struct CompiledCustomRule {
    pub spec: CustomRuleSpec,
    pub regex: Regex,
}

impl CompiledCustomRule {
    pub fn from_input(input: CustomRuleInput) -> Result<Self> {
        let severity = match input.severity.as_deref() {
            Some(s) => Severity::parse_filter(s)
                .ok_or_else(|| anyhow::anyhow!("Invalid custom rule severity '{s}'"))?,
            None => Severity::Minor,
        };
        let category = match input.category.as_deref() {
            Some(c) => IssueCategory::parse_str(c)
                .ok_or_else(|| anyhow::anyhow!("Invalid custom rule category '{c}'"))?,
            None => IssueCategory::AlgorithmCpu,
        };
        let mut languages = Vec::new();
        for raw_lang in input.languages {
            if raw_lang.eq_ignore_ascii_case("all") {
                languages.clear();
                break;
            }
            let lang = Language::parse_filter(&raw_lang)
                .ok_or_else(|| anyhow::anyhow!("Unknown custom rule language '{raw_lang}'"))?;
            languages.push(lang);
        }
        let regex = Regex::new(&input.pattern)
            .with_context(|| format!("Invalid regex pattern in custom rule '{}'", input.id))?;
        let spec = CustomRuleSpec {
            id: input.id.trim().to_ascii_uppercase(),
            title: input.title,
            severity,
            category,
            languages,
            pattern: input.pattern,
            impact: input
                .impact
                .unwrap_or_else(|| "Custom sustainability rule violation detected.".to_string()),
            recommendation: input.recommendation,
            remediation_cost: input
                .remediation_cost
                .unwrap_or_else(|| "10min".to_string()),
            remediation_minutes: input.remediation_minutes.unwrap_or(10),
            tags: if input.tags.is_empty() {
                vec!["custom".to_string(), "eco-design".to_string()]
            } else {
                input.tags
            },
        };
        Ok(Self { spec, regex })
    }

    /// Parses inline custom rule format:
    /// `ID|TITLE|LANGUAGES|SEVERITY|REGEX|RECOMMENDATION` (4 to 6 pipe-separated fields)
    pub fn from_inline_spec(raw: &str) -> Result<Self> {
        let parts: Vec<&str> = raw.split('|').map(|p| p.trim()).collect();
        if parts.len() < 4 {
            anyhow::bail!(
                "Invalid inline custom rule '{raw}'. Expected `ID|TITLE|LANGS|PATTERN[|SEVERITY|FIX]`"
            );
        }
        let (langs, pattern, severity, recommendation) = if parts.len() == 4 {
            (
                parts[2],
                parts[3],
                None,
                "Refactor according to custom sustainability rule".to_string(),
            )
        } else if parts.len() == 5 {
            (parts[2], parts[3], None, parts[4].to_string())
        } else {
            (
                parts[2],
                parts[4],
                Some(parts[3].to_string()),
                parts[5..].join(" | "),
            )
        };

        let languages: Vec<String> = langs
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        Self::from_input(CustomRuleInput {
            id: parts[0].to_string(),
            title: parts[1].to_string(),
            severity,
            category: None,
            languages,
            pattern: pattern.to_string(),
            impact: None,
            recommendation,
            remediation_cost: None,
            remediation_minutes: None,
            tags: vec!["custom".to_string()],
        })
    }

    pub fn load_file(path: &Path) -> Result<Vec<Self>> {
        let raw = fs::read_to_string(path)
            .with_context(|| format!("Failed to read custom rule file {}", path.display()))?;
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();

        let wrapper: CustomRuleFileWrapper = if ext == "json" {
            if raw.trim_start().starts_with('[') {
                let rules: Vec<CustomRuleInput> = serde_json::from_str(&raw)?;
                CustomRuleFileWrapper {
                    custom_rules: rules,
                    rules: Vec::new(),
                }
            } else {
                serde_json::from_str(&raw)?
            }
        } else {
            toml::from_str(&raw).with_context(|| {
                format!("Failed to parse TOML custom rules in {}", path.display())
            })?
        };

        let mut compiled = Vec::new();
        for r in wrapper.custom_rules.into_iter().chain(wrapper.rules) {
            compiled.push(Self::from_input(r)?);
        }
        Ok(compiled)
    }
}

impl ConfigFile {
    /// Loads `.ecoscan.toml` from `root` or walks ancestor directories up to the repo boundary.
    pub fn load_from_dir(root: &Path) -> Option<Self> {
        Self::load_checked(root).ok()
    }

    pub fn load_checked(root: &Path) -> Result<Self> {
        Self::load_with_pack(root, None)
    }

    pub fn load_with_pack(root: &Path, pack: Option<&str>) -> Result<Self> {
        let absolute = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let root = absolute.as_path();
        let mut cur = if root.is_file() {
            root.parent()
        } else {
            Some(root)
        };
        let mut found: Option<PathBuf> = None;
        while let Some(dir) = cur {
            let candidate = dir.join(".ecoscan.toml");
            if candidate.is_file() {
                found = Some(candidate);
                break;
            }
            if dir.join(".git").exists() {
                break;
            }
            cur = dir.parent();
        }
        let mut cfg: Self = if let Some(path) = found {
            toml::from_str(&fs::read_to_string(&path)?)
                .with_context(|| format!("Invalid {}", path.display()))?
        } else {
            Self::default()
        };
        cfg.apply_policy(pack)?;
        Ok(cfg)
    }

    pub fn apply_policy(&mut self, pack: Option<&str>) -> Result<()> {
        if let Some(required) = self.rules.require_suppression_reason {
            self.policy.require_suppression_reason = required;
        }
        self.policy.suppression_expiry_days = self
            .rules
            .suppression_expiry_days
            .or(self.policy.suppression_expiry_days);
        if self.rules.approved.is_some() || self.rules.experimental.is_some() {
            self.statuses.clear();
            if self.rules.approved.unwrap_or(true) {
                self.statuses.push("approved".into())
            }
            if self.rules.experimental.unwrap_or(true) {
                self.statuses
                    .extend(["in-progress".to_owned(), "open-pr".to_owned()]);
            }
            anyhow::ensure!(
                !self.statuses.is_empty(),
                "At least one rule maturity group must be enabled"
            );
        }
        let policy = &self.policy;
        anyhow::ensure!(
            policy.version.as_deref().is_none_or(|v| v == "1.0"),
            "Unsupported policy version"
        );
        match pack.or(policy.pack.as_deref()) {
            Some("enterprise") => {
                self.quality_gate.max_critical.get_or_insert(0);
                self.quality_gate.min_eco_score.get_or_insert(85.0);
            }
            Some("frontend") => {
                self.languages = vec!["vue", "js", "ts", "html", "css"]
                    .into_iter()
                    .map(String::from)
                    .collect()
            }
            Some("backend") => {
                self.languages = vec![
                    "rust", "go", "java", "python", "sql", "csharp", "kotlin", "php", "ruby", "ts",
                    "js",
                ]
                .into_iter()
                .map(String::from)
                .collect()
            }
            Some("ai") => self.languages = vec!["python".into()],
            Some(other) => anyhow::bail!("Unknown policy pack {other}"),
            None => {}
        }
        let gate = &mut self.quality_gate;
        gate.min_coverage = policy.minimum_coverage.or(gate.min_coverage);
        gate.min_eco_score = policy.minimum_score.or(gate.min_eco_score);
        gate.max_critical = policy.maximum_critical.or(gate.max_critical);
        gate.max_high = policy.maximum_major.or(gate.max_high);
        for v in [gate.min_coverage, gate.min_eco_score]
            .into_iter()
            .flatten()
        {
            anyhow::ensure!(
                (0.0..=100.0).contains(&v),
                "Score and coverage must be in 0..100"
            );
        }
        Ok(())
    }

    /// Converts declarative `.ecoscan.toml` settings into an active `ScanFilter`.
    pub fn to_scan_filter(&self) -> Result<ScanFilter> {
        let mut filter = ScanFilter {
            policy: self.policy.clone(),
            ..Default::default()
        };

        if !self.languages.is_empty()
            && !self.languages.iter().any(|l| l.eq_ignore_ascii_case("all"))
        {
            let mut set = HashSet::new();
            for l in &self.languages {
                let parsed = Language::parse_filter(l)
                    .ok_or_else(|| anyhow::anyhow!("Unknown language filter in config: '{l}'"))?;
                set.insert(parsed);
            }
            filter.languages = Some(set);
        }

        if !self.statuses.is_empty() && !self.statuses.iter().any(|s| s.eq_ignore_ascii_case("all"))
        {
            let mut set = HashSet::new();
            for s in &self.statuses {
                let parsed = RuleStatus::parse_filter(s)
                    .ok_or_else(|| anyhow::anyhow!("Unknown status filter in config: '{s}'"))?;
                set.insert(parsed);
            }
            filter.statuses = set;
        }

        if !self.sources.is_empty() && !self.sources.iter().any(|s| s.eq_ignore_ascii_case("all")) {
            let mut set = HashSet::new();
            for s in &self.sources {
                let parsed = RuleSource::parse_filter(s)
                    .ok_or_else(|| anyhow::anyhow!("Unknown source filter in config: '{s}'"))?;
                set.insert(parsed);
            }
            filter.sources = Some(set);
        }

        if let Some(ref sev_str) = self.min_severity {
            filter.min_severity = Severity::parse_filter(sev_str)
                .ok_or_else(|| anyhow::anyhow!("Unknown severity in config: '{sev_str}'"))?;
        }

        filter.include_deprecated = self.include_deprecated;

        for custom_input in &self.custom_rules {
            filter
                .custom_rules
                .push(CompiledCustomRule::from_input(custom_input.clone())?);
        }

        let inc: HashSet<String> = self
            .include_rules
            .iter()
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty())
            .collect();
        if !inc.is_empty() {
            filter.include_rules = Some(inc);
        }

        filter.exclude_rules = self
            .exclude_rules
            .iter()
            .map(|r| r.trim().to_ascii_uppercase())
            .filter(|r| !r.is_empty())
            .collect();

        filter.ignore = IgnoreMatcher::new(self.ignore.clone());
        Ok(filter)
    }

    pub fn starter_toml() -> &'static str {
        r#"# EcoScan Sustainability Configuration (.ecoscan.toml)
# Rules span Creedengo / ecoCode, CAST Highlight, GSF, RGESN 2024, Green Web Foundation, and Green Metrics Tool.

# Leave empty to scan all supported languages
languages = []

# Rule maturity levels: "approved", "in-progress", "open-pr"
statuses = ["approved", "in-progress", "open-pr"]

# Originating frameworks (empty = all): "creedengo", "cast", "gsf", "rgesn2024", "gwf", "gmt"
sources = []

# Minimum severity to report: "info", "minor", "major", "critical"
min_severity = "info"

# Optional CI threshold: exit 1 when issues at or above this severity exist
# fail_on = "major"

# Include rules marked deprecated for a language
include_deprecated = false

# Allowlist or denylist of rule IDs (e.g. ["GCI72", "GCI74"])
include_rules = []
exclude_rules = []

# Ignore by rule ID, rule name substring, file name, or folder path
ignore = []

# Extra glob patterns to exclude from scanning
exclude_paths = [
  "**/generated/**",
  "**/migrations/**",
]

# Optional SQLite scan history database path (defaults to ~/.ecoscan/history.db)
# history_db = ".ecoscan/history.db"
# no_history = false

# Optional versioned thresholds and suppression controls
# [policy]
# version = "1.0"
# minimum_coverage = 90
# [rules]
# approved = true
# experimental = false
# require_suppression_reason = true
# suppression_expiry_days = 90

# Company / team ownership metadata for organization-wide dashboards
[organization]
# org = "acme-corp"
# team = "platform-core"
# service = "billing-api"
# environment = "production"

# Default deployment & cloud carbon estimation parameters
[carbon]
# profile = "aws-us-east-1"   # onprem | aws-us-east-1 | aws-eu-west-3 | aws-eu-north-1 | gcp-europe-north1 | azure-eastus
# instance = "m7g.xlarge"
# grid_intensity = 415.76     # gCO2eq/kWh
# pue = 1.14
# monthly_requests = 1000000.0
# monthly_payload_gb = 50.0

# Quality gate & Sustainability SLO policy
[quality_gate]
# max_critical = 0
# max_high = 5
# max_medium = 20
# max_low = 50
# max_per_rule = 5
# min_eco_score = 80.0
# max_sci_g_per_1k_req = 120.0
# fail_on_regression = false
# [quality_gate.rule_limits]
# "CAST-06" = 0

# Define custom project-specific sustainability rules:
# [[custom_rules]]
# id = "CUSTOM-001"
# title = "Avoid synchronous sleep in request handlers"
# severity = "major"
# category = "cpu"
# languages = ["python", "rust"]
# pattern = "time\\.sleep\\("
# impact = "Blocking worker threads increases idle compute and memory residency."
# recommendation = "Use async sleep or event-driven timers."
"#
    }
}

/// Unified filter supporting ignore by rule ID, rule name, file name, or folder.
#[derive(Debug, Clone, Default)]
pub struct IgnoreMatcher {
    patterns: Vec<String>,
}

impl IgnoreMatcher {
    pub fn patterns(&self) -> &[String] {
        &self.patterns
    }

    pub fn new(patterns: Vec<String>) -> Self {
        Self {
            patterns: patterns
                .into_iter()
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty())
                .collect(),
        }
    }

    pub fn is_path_ignored(&self, path: &Path) -> bool {
        if self.patterns.is_empty() {
            return false;
        }
        let path_str = path
            .to_string_lossy()
            .replace('\\', "/")
            .to_ascii_lowercase();
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();

        for raw in &self.patterns {
            let pat = raw
                .replace('\\', "/")
                .trim_matches('/')
                .to_ascii_lowercase();
            if pat.is_empty() {
                continue;
            }
            if file_name == pat || simple_glob_match(&pat, &file_name) {
                return true;
            }
            // Match any folder/path segment or explicit path substring
            if path.components().any(|c| {
                c.as_os_str()
                    .to_str()
                    .map(|s| s.to_ascii_lowercase() == pat)
                    .unwrap_or(false)
            }) {
                return true;
            }
            if pat.contains('/') && path_str.contains(&pat) {
                return true;
            }
        }
        false
    }

    pub fn is_rule_ignored(&self, rule_id: &str, rule_title: &str) -> bool {
        if self.patterns.is_empty() {
            return false;
        }
        let id_lower = rule_id.to_ascii_lowercase();
        let title_lower = rule_title.to_ascii_lowercase();
        for raw in &self.patterns {
            let pat = raw.to_ascii_lowercase();
            if pat == id_lower {
                return true;
            }
            // Substring match against rule name when pattern looks like a name or multi-char rule title
            if !pat.contains('/')
                && !pat.contains('.')
                && pat.len() >= 3
                && title_lower.contains(&pat)
            {
                return true;
            }
        }
        false
    }
}

fn simple_glob_match(pat: &str, text: &str) -> bool {
    if !pat.contains('*') {
        return pat == text;
    }
    let parts: Vec<&str> = pat.split('*').collect();
    if parts.len() == 2 && parts[0].is_empty() {
        return text.ends_with(parts[1]);
    }
    if parts.len() == 2 && parts[1].is_empty() {
        return text.starts_with(parts[0]);
    }
    false
}

/// Active filtering options applied during a scan.
#[derive(Debug, Clone)]
pub struct ScanFilter {
    pub components: crate::components::Map,
    pub affected: bool,
    pub policy: Policy,
    pub languages: Option<HashSet<Language>>,
    pub statuses: HashSet<RuleStatus>,
    pub sources: Option<HashSet<RuleSource>>,
    pub min_severity: Severity,
    pub include_rules: Option<HashSet<String>>,
    pub exclude_rules: HashSet<String>,
    pub ignore: IgnoreMatcher,
    pub include_deprecated: bool,
    pub custom_rules: Vec<CompiledCustomRule>,
}

impl Default for ScanFilter {
    fn default() -> Self {
        let mut statuses = HashSet::new();
        statuses.insert(RuleStatus::Approved);
        statuses.insert(RuleStatus::InProgress);
        statuses.insert(RuleStatus::OpenPr);
        Self {
            components: Default::default(),
            affected: false,
            policy: Default::default(),
            languages: None,
            statuses,
            sources: None,
            min_severity: Severity::Info,
            include_rules: None,
            exclude_rules: HashSet::new(),
            ignore: IgnoreMatcher::default(),
            include_deprecated: false,
            custom_rules: Vec::new(),
        }
    }
}

impl ScanFilter {
    pub fn matches_language(&self, lang: Language) -> bool {
        match &self.languages {
            Some(set) => set.contains(&lang),
            None => true,
        }
    }

    pub fn matches_rule(&self, rule: &RuleMetadata, lang: Language) -> bool {
        if !rule.languages.contains(&lang) {
            return false;
        }
        if let Some(sources) = &self.sources {
            if !sources.contains(&rule.source) {
                return false;
            }
        }
        if rule.status == RuleStatus::Deprecated && !self.include_deprecated {
            return false;
        }
        if rule.status != RuleStatus::Deprecated && !self.statuses.contains(&rule.status) {
            return false;
        }
        if rule.severity < self.min_severity {
            return false;
        }
        let id_upper = rule.id.to_ascii_uppercase();
        if self.exclude_rules.contains(&id_upper) {
            return false;
        }
        if self.ignore.is_rule_ignored(rule.id, rule.title) {
            return false;
        }
        if let Some(inc) = &self.include_rules {
            if !inc.contains(&id_upper) {
                return false;
            }
        }
        true
    }

    /// Computes a deterministic SHA-256 cache invalidation key covering all active filter settings.
    pub fn signature(&self) -> String {
        let mut langs: Vec<&str> = self
            .languages
            .as_ref()
            .map(|s| s.iter().map(|l| l.slug()).collect())
            .unwrap_or_default();
        langs.sort_unstable();

        let mut statuses: Vec<&str> = self.statuses.iter().map(|s| s.label()).collect();
        statuses.sort_unstable();

        let mut sources: Vec<&str> = self
            .sources
            .as_ref()
            .map(|s| s.iter().map(|x| x.short_label()).collect())
            .unwrap_or_default();
        sources.sort_unstable();

        let mut inc: Vec<&str> = self
            .include_rules
            .as_ref()
            .map(|s| s.iter().map(String::as_str).collect())
            .unwrap_or_default();
        inc.sort_unstable();

        let mut exc: Vec<&str> = self.exclude_rules.iter().map(String::as_str).collect();
        exc.sort_unstable();

        let custom: Vec<String> = self
            .custom_rules
            .iter()
            .map(|c| {
                format!(
                    "{}|{}|{}|{}",
                    c.spec.id,
                    c.spec.severity.label(),
                    c.spec.pattern,
                    c.spec
                        .languages
                        .iter()
                        .map(|l| l.slug())
                        .collect::<Vec<_>>()
                        .join(",")
                )
            })
            .collect();

        // Local builds can change the catalogue without a package version bump.
        static CATALOG: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
            let bytes = serde_json::to_vec(crate::registry::all_rules())
                .expect("static rule metadata must serialize");
            crate::cache::sha256_hex(&bytes)
        });
        let repr = format!(
            "v={}|catalog={}|langs={}|st={}|src={}|minsev={}|dep={}|inc={}|exc={}|ign={}|cust={}",
            env!("CARGO_PKG_VERSION"),
            CATALOG.as_str(),
            langs.join(","),
            statuses.join(","),
            sources.join(","),
            self.min_severity.label(),
            self.include_deprecated,
            inc.join(","),
            exc.join(","),
            self.ignore.patterns().join(","),
            custom.join(";")
        );
        crate::cache::sha256_hex(repr.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignore_matcher_handles_rule_id_name_file_and_folder() {
        let matcher = IgnoreMatcher::new(vec![
            "GCI74".to_string(),
            "ObjectMapper".to_string(),
            "legacy".to_string(),
            "ignored.py".to_string(),
            "*.min.js".to_string(),
        ]);

        assert!(matcher.is_rule_ignored("GCI74", "Don't use SELECT *"));
        assert!(matcher.is_rule_ignored("GCI604", "Avoid repeated ObjectMapper creation"));
        assert!(!matcher.is_rule_ignored("GCI72", "Avoid SQL request in loop"));
        assert!(matcher.is_path_ignored(Path::new("src/legacy/OldService.java")));
        assert!(matcher.is_path_ignored(Path::new("scripts/ignored.py")));
        assert!(matcher.is_path_ignored(Path::new("dist/app.min.js")));
        assert!(!matcher.is_path_ignored(Path::new("src/App.java")));
    }

    #[test]
    fn custom_rule_parses_inline_spec() {
        let rule = CompiledCustomRule::from_inline_spec(
            "CUSTOM-01|Avoid dbg! macro|rust|minor|dbg!\\(|Remove debug macro before production",
        )
        .unwrap();
        assert_eq!(rule.spec.id, "CUSTOM-01");
        assert_eq!(rule.spec.languages, vec![Language::Rust]);
        assert!(rule.regex.is_match("dbg!(x);"));
    }
}
