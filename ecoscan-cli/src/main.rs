use anyhow::{Context, Result};
use clap::{CommandFactory, Parser};
use clap_complete::{generate, Shell};
use colored::control;
use ecoscan::api_client::{publish_payload, resolve_api_token, resolve_api_url};
use ecoscan::audit::audit_project_dependencies;
use ecoscan::bench::{run_benchmark, BenchOptions};
use ecoscan::cache::{InMemoryScanCache, ScanCacheBackend};
use ecoscan::carbon::{
    compare_deployment_scenarios, estimate_carbon_impact, parse_electricity_maps_json,
    DeploymentProfile, ScenarioSpec,
};
use ecoscan::cli::{
    AuditArgs, BenchArgs, CacheAction, CacheArgs, Cli, Commands, CompareArgs, CompletionShell,
    CompletionsArgs, CorrelateArgs, DiffArgs, EstimateArgs, ExportArgs, FixArgs, HistoryArgs,
    InitArgs, OutputFormat, RulesArgs, ScanArgs, ServeArgs, StatsArgs, SuppressArgs,
    TelemetrySourceArg, UpgradeArgs,
};
use ecoscan::config::{CompiledCustomRule, ConfigFile, IgnoreMatcher, ScanFilter};
use ecoscan::fixer;
use ecoscan::lsp;
use ecoscan::model::{
    evaluate_quality_gate, BaselineFile, Language, OrgMetadata, RuleMetadata, RuleSource,
    RuleStatus, Severity,
};
use ecoscan::output::terminal::{
    print_audit_report, print_bench_report, print_cache_prune, print_cache_stats,
    print_carbon_estimate_report, print_compare_report, print_correlate_summary, print_diff_report,
    print_explain, print_fix_summary, print_history_prune, print_history_saved_notice,
    print_history_table, print_languages, print_rules_table, print_stats_dashboard,
    print_suppress_outcome, print_telemetry_calibration_report, print_tool_overview,
    print_upgrade_report,
};
use ecoscan::output::{emit_enriched_report_with_top, html::write_html_report_enriched};
use ecoscan::project::detect_project_profile;
use ecoscan::registry;
use ecoscan::scanner::{
    build_baseline, collect_candidate_files, compare_against_baseline, run_scan_with_cache,
    run_scan_with_scope, ScanOptions, ScanScope,
};
use ecoscan::server::serve_dashboard;
use ecoscan::storage::{default_db_path, FilterSnapshot, HistoryStore};
use ecoscan::suppress::{
    apply_config_suppression, apply_inline_suppression, ConfigSuppressOptions,
    InlineSuppressOptions,
};
use ecoscan::telemetry::{
    build_otlp_metrics_from_dashboard, build_otlp_metrics_from_envelope,
    compute_calibration_report, parse_codecarbon_csv, parse_otlp_headers,
    parse_prometheus_watt_lines, push_otlp_metrics, resolve_otlp_endpoint, EnrichedScanEnvelope,
    TelemetrySourceKind,
};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn main() {
    if let Err(err) = run() {
        eprintln!("Error: {err:#}");
        process::exit(2);
    }
}

fn outbox(dir: Option<PathBuf>) -> Result<ecoscan::outbox::Outbox> {
    let dir = dir.unwrap_or_else(|| default_db_path().with_file_name("delivery"));
    ecoscan::outbox::Outbox::open(&dir)
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    if cli.no_color {
        control::set_override(false);
    }

    if cli.version {
        println!(
            "ecoscan {} (ecoCode rules engine v{})",
            env!("CARGO_PKG_VERSION"),
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    }

    let org_cli = OrgMetadata {
        org: cli.org.clone(),
        team: cli.team.clone(),
        service: cli.service.clone(),
        environment: cli.env_name.clone(),
    };
    let db_override = cli.db.clone();
    let skip_history = cli.no_history;

    match cli.command {
        Some(Commands::Publish { action, queue_dir }) => {
            use ecoscan::cli::PublishAction;
            let queue = outbox(queue_dir)?;
            match action {
                PublishAction::Pending => println!("{}", serde_json::to_string(&queue.pending()?)?),
                PublishAction::Retry {
                    api_url,
                    api_ca_cert,
                } => {
                    let base =
                        resolve_api_url(api_url.as_deref()).context("Missing API endpoint")?;
                    let count = queue.retry(
                        &base,
                        resolve_api_token(None).as_deref(),
                        api_ca_cert.as_deref(),
                    )?;
                    println!("Delivered {count} queued scans");
                }
            }
            Ok(())
        }
        Some(Commands::Workload { input }) => {
            let report = ecoscan::measure::workload::compare(input.as_deref())?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            Ok(())
        }
        Some(Commands::Capacity { files }) => {
            let report = ecoscan::capacity::inspect(&files)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            Ok(())
        }
        Some(Commands::Measure(args)) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&ecoscan::measure::run(args)?)?
            );
            Ok(())
        }
        Some(Commands::Sci(inputs)) => {
            let mut result = inputs.calculate()?;
            if let Some(repository) = &inputs.record_for {
                let body = inputs.measurement(repository)?;
                result["receipt"] = ecoscan::api_client::record_measurement(&body)?;
            }
            println!("{result}");
            Ok(())
        }
        Some(Commands::Evidence { input }) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&ecoscan::evidence::evaluate(&input)?)?
            );
            Ok(())
        }
        Some(Commands::Plan { path, evidence }) => {
            let validation = evidence
                .as_deref()
                .map(ecoscan::evidence::evaluate)
                .transpose()?;
            let cfg = ConfigFile::load_checked(&path)?;
            let (filter, _) = build_filter_and_snapshot(&FilterInputs {
                file_cfg: &cfg,
                languages: &[],
                statuses: &[],
                sources: &[],
                min_severity: None,
                include_deprecated: false,
                exclude_rules: &[],
                cli_ignore: &cli.ignore,
                cli_rules: &cli.rules,
            })?;
            let report = ecoscan::scanner::run_scan(&ScanOptions {
                root: path,
                filter,
                exclude_globs: cfg.exclude_paths,
                respect_ignore: true,
                threads: None,
            })?;
            println!(
                "{}",
                serde_json::to_string_pretty(&ecoscan::review::plan_with_evidence(
                    &report,
                    validation.as_ref()
                ))?
            );
            Ok(())
        }
        Some(Commands::Doctor { path, online }) => ecoscan::review::doctor(&path, online),
        Some(Commands::Scan(args)) => cmd_scan(
            *args,
            &cli.ignore,
            &cli.rules,
            cli.html,
            db_override,
            skip_history,
            org_cli,
        ),
        Some(Commands::Estimate(args)) => cmd_estimate(args, &cli.ignore, &cli.rules),
        Some(Commands::Fix(args)) => cmd_fix(args, &cli.ignore, &cli.rules),
        Some(Commands::Lsp) => lsp::run_lsp_stdio(),
        Some(Commands::Completions(args)) => cmd_completions(args),
        Some(Commands::Audit(args)) => cmd_audit(args),
        Some(Commands::Correlate(args)) => cmd_correlate(args, db_override),
        Some(Commands::Export(args)) => cmd_export(args, db_override, org_cli),
        Some(Commands::Serve(args)) => cmd_serve(args, db_override, org_cli),
        Some(Commands::History(args)) => cmd_history(args, db_override, cli.html, org_cli),
        Some(Commands::Stats(args)) => cmd_stats(args, db_override, org_cli),
        Some(Commands::Diff(args)) => cmd_diff(args, db_override),
        Some(Commands::Rules(args)) => cmd_rules(args),
        Some(Commands::Explain(args)) => {
            if !print_explain(&args.rule_id) {
                anyhow::bail!(
                    "Unknown Ecoscan rule ID '{}'. Run `ecoscan rules` to see all supported rules.",
                    args.rule_id
                );
            }
            Ok(())
        }
        Some(Commands::Languages) => {
            print_languages();
            Ok(())
        }
        Some(Commands::Init(args)) => cmd_init(args),
        Some(Commands::Cache(args)) => cmd_cache(args, db_override),
        Some(Commands::Bench(args)) => cmd_bench(args, db_override, skip_history),
        Some(Commands::Compare(args)) => cmd_compare(args),
        Some(Commands::Suppress(args)) => cmd_suppress(args, &cli.rules, &cli.ignore),
        Some(Commands::Upgrade(args)) => cmd_upgrade(args),
        None => {
            if cli.html.is_some() || !cli.ignore.is_empty() || !cli.rules.is_empty() {
                let args = ScanArgs {
                    path: PathBuf::from("."),
                    format: OutputFormat::Terminal,
                    ..ScanArgs::default()
                };
                cmd_scan(
                    args,
                    &cli.ignore,
                    &cli.rules,
                    cli.html,
                    db_override,
                    skip_history,
                    org_cli,
                )
            } else {
                print_tool_overview();
                Ok(())
            }
        }
    }
}

fn resolve_scan_scope(staged: bool, changed: bool, since: Option<&str>) -> ScanScope {
    if let Some(ref_name) = since {
        ScanScope::GitSince(ref_name.to_string())
    } else if changed {
        ScanScope::GitChanged
    } else if staged {
        ScanScope::GitStaged
    } else {
        ScanScope::Full
    }
}

struct FilterInputs<'a> {
    file_cfg: &'a ConfigFile,
    languages: &'a [String],
    statuses: &'a [String],
    sources: &'a [String],
    min_severity: Option<&'a str>,
    include_deprecated: bool,
    exclude_rules: &'a [String],
    cli_ignore: &'a [String],
    cli_rules: &'a [String],
}

fn build_filter_and_snapshot(inputs: &FilterInputs<'_>) -> Result<(ScanFilter, FilterSnapshot)> {
    let file_cfg = inputs.file_cfg;
    let languages = inputs.languages;
    let statuses = inputs.statuses;
    let sources = inputs.sources;
    let min_severity = inputs.min_severity;
    let include_deprecated = inputs.include_deprecated;
    let exclude_rules = inputs.exclude_rules;
    let cli_ignore = inputs.cli_ignore;
    let cli_rules = inputs.cli_rules;
    let mut filter = ScanFilter {
        policy: file_cfg.policy.clone(),
        ..Default::default()
    };

    let raw_langs = if !languages.is_empty() {
        languages
    } else {
        &file_cfg.languages
    };
    if !raw_langs.is_empty() && !raw_langs.iter().any(|l| l.eq_ignore_ascii_case("all")) {
        let mut set = HashSet::new();
        for l in raw_langs {
            let parsed = Language::parse_filter(l)
                .ok_or_else(|| anyhow::anyhow!("Unknown language filter: '{l}'"))?;
            set.insert(parsed);
        }
        filter.languages = Some(set);
    }

    let raw_statuses = if !statuses.is_empty() {
        statuses
    } else {
        &file_cfg.statuses
    };
    if !raw_statuses.is_empty() && !raw_statuses.iter().any(|s| s.eq_ignore_ascii_case("all")) {
        let mut set = HashSet::new();
        for s in raw_statuses {
            let parsed = RuleStatus::parse_filter(s)
                .ok_or_else(|| anyhow::anyhow!("Unknown status filter: '{s}'"))?;
            set.insert(parsed);
        }
        filter.statuses = set;
    }

    let raw_sources = if !sources.is_empty() {
        sources
    } else {
        &file_cfg.sources
    };
    if !raw_sources.is_empty() && !raw_sources.iter().any(|s| s.eq_ignore_ascii_case("all")) {
        let mut set = HashSet::new();
        for s in raw_sources {
            let parsed = RuleSource::parse_filter(s)
                .ok_or_else(|| anyhow::anyhow!("Unknown rule source filter: '{s}'"))?;
            set.insert(parsed);
        }
        filter.sources = Some(set);
    }

    if let Some(sev_str) = min_severity.or(file_cfg.min_severity.as_deref()) {
        filter.min_severity = Severity::parse_filter(sev_str)
            .ok_or_else(|| anyhow::anyhow!("Unknown severity: '{sev_str}'"))?;
    }

    filter.include_deprecated = include_deprecated || file_cfg.include_deprecated;

    for custom_input in &file_cfg.custom_rules {
        filter
            .custom_rules
            .push(CompiledCustomRule::from_input(custom_input.clone())?);
    }

    let mut selected_rule_ids: Vec<String> = file_cfg
        .include_rules
        .iter()
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty())
        .collect();

    for raw in cli_rules {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        let is_file = lower.ends_with(".toml")
            || lower.ends_with(".json")
            || (Path::new(trimmed).exists() && Path::new(trimmed).is_file());
        if trimmed.contains('|') {
            filter
                .custom_rules
                .push(CompiledCustomRule::from_inline_spec(trimmed)?);
        } else if is_file {
            let loaded = CompiledCustomRule::load_file(Path::new(trimmed))?;
            filter.custom_rules.extend(loaded);
        } else {
            for part in trimmed.split(',') {
                let p = part.trim();
                if !p.is_empty() {
                    selected_rule_ids.push(p.to_ascii_uppercase());
                }
            }
        }
    }

    for id in &selected_rule_ids {
        anyhow::ensure!(
            !registry::CATALOG_ONLY.contains(&id.as_str()),
            "{id} is a catalog reference without an automatic detector"
        );
        anyhow::ensure!(
            !registry::find_rules_by_id(id).is_empty()
                || filter
                    .custom_rules
                    .iter()
                    .any(|r| r.spec.id.eq_ignore_ascii_case(id)),
            "Unknown rule {id}"
        );
    }
    if !selected_rule_ids.is_empty() {
        filter.include_rules = Some(selected_rule_ids.clone().into_iter().collect());
    }

    filter.exclude_rules = file_cfg
        .exclude_rules
        .iter()
        .chain(exclude_rules.iter())
        .map(|r| r.trim().to_ascii_uppercase())
        .filter(|r| !r.is_empty())
        .collect();

    let mut ignore_patterns = file_cfg.ignore.clone();
    ignore_patterns.extend(cli_ignore.iter().cloned());
    filter.ignore = IgnoreMatcher::new(ignore_patterns.clone());

    let snapshot = FilterSnapshot {
        digest: None,
        languages: raw_langs.to_vec(),
        statuses: raw_statuses.to_vec(),
        sources: raw_sources.to_vec(),
        min_severity: filter.min_severity.label().to_string(),
        include_rules: selected_rule_ids,
        exclude_rules: filter.exclude_rules.iter().cloned().collect(),
        ignore_patterns,
        custom_rule_ids: filter
            .custom_rules
            .iter()
            .map(|r| r.spec.id.clone())
            .collect(),
        include_deprecated: filter.include_deprecated,
    };

    Ok((filter, snapshot))
}

#[allow(clippy::too_many_arguments)]
fn cmd_scan(
    args: ScanArgs,
    cli_ignore: &[String],
    cli_rules: &[String],
    cli_html: Option<PathBuf>,
    cli_db: Option<PathBuf>,
    cli_no_history: bool,
    org_cli: OrgMetadata,
) -> Result<()> {
    let file_cfg = ConfigFile::load_with_pack(&args.path, args.policy_pack.as_deref())?;
    if args.async_upload || args.publish || args.api_strict || args.queue_on_failure {
        anyhow::ensure!(
            resolve_api_url(args.api_url.as_deref()).is_some(),
            "Set --api-url or ECOSCAN_API_URL"
        );
    }
    let (mut filter, mut snapshot) = build_filter_and_snapshot(&FilterInputs {
        file_cfg: &file_cfg,
        languages: &args.languages,
        statuses: &args.statuses,
        sources: &args.sources,
        min_severity: args.min_severity.as_deref(),
        include_deprecated: args.include_deprecated,
        exclude_rules: &args.exclude_rules,
        cli_ignore,
        cli_rules,
    })?;

    let pack = args
        .rule_pack
        .as_deref()
        .map(|p| ecoscan::scope::select(p, &mut filter))
        .transpose()?;
    if let Some(p) = &pack {
        snapshot.include_rules = p.rule_ids.clone();
    }
    let org = OrgMetadata {
        org: org_cli.org.or_else(|| file_cfg.organization.org.clone()),
        team: org_cli.team.or_else(|| file_cfg.organization.team.clone()),
        service: org_cli
            .service
            .or_else(|| file_cfg.organization.service.clone()),
        environment: org_cli
            .environment
            .or_else(|| file_cfg.organization.environment.clone()),
    };

    let mut gate_policy = file_cfg.quality_gate.clone();
    gate_policy.min_coverage = args.min_coverage.or(gate_policy.min_coverage);
    if let Some(n) = gate_policy.min_coverage {
        anyhow::ensure!((0.0..=100.0).contains(&n), "Coverage must be 0..100");
    }
    if args.max_critical.is_some() {
        gate_policy.max_critical = args.max_critical;
    }
    if args.max_high.is_some() {
        gate_policy.max_high = args.max_high;
    }
    if args.max_medium.is_some() {
        gate_policy.max_medium = args.max_medium;
    }
    if args.max_low.is_some() {
        gate_policy.max_low = args.max_low;
    }
    if args.max_total.is_some() {
        gate_policy.max_total = args.max_total;
    }
    if args.max_per_rule.is_some() {
        gate_policy.max_per_rule = args.max_per_rule;
    }
    if args.min_score.is_some() {
        gate_policy.min_eco_score = args.min_score;
    }
    if args.max_sci.is_some() {
        gate_policy.max_sci_g_per_1k_req = args.max_sci;
    }
    if args.fail_on_regression {
        gate_policy.fail_on_regression = true;
    }
    for spec in &args.max_rule {
        let Some((rule_id, limit_str)) = spec.split_once('=') else {
            anyhow::bail!("Invalid --max-rule `{spec}` (expected RULE_ID=N)");
        };
        let cap = limit_str
            .trim()
            .parse::<usize>()
            .with_context(|| format!("Invalid integer limit in --max-rule `{spec}`"))?;
        gate_policy
            .rule_limits
            .insert(rule_id.trim().to_ascii_uppercase(), cap);
    }
    if let Some(fail_str) = args.fail_on.as_deref().or(file_cfg.fail_on.as_deref()) {
        gate_policy.fail_on_severity = Some(
            Severity::parse_filter(fail_str)
                .ok_or_else(|| anyhow::anyhow!("Unknown fail-on severity: '{fail_str}'"))?,
        );
    }

    let mut exclude_globs = file_cfg.exclude_paths.clone();
    exclude_globs.extend(args.exclude.clone());

    let scope = resolve_scan_scope(args.staged, args.changed, args.since.as_deref());
    let project_profile = detect_project_profile(&args.path);
    filter.components =
        ecoscan::components::resolve(&project_profile, file_cfg.components.clone())?;
    filter.affected = args.affected;
    if args.affected {
        ecoscan::components::manifest_edges(&args.path, &project_profile, &mut filter.components);
    }
    anyhow::ensure!(
        !args.affected || (args.changed || args.since.is_some()) && args.path.is_dir(),
        "--affected requires --changed or --since and a directory"
    );
    let mut scan_opts = ScanOptions {
        root: args.path.clone(),
        filter,
        exclude_globs,
        respect_ignore: !args.no_ignore,
        threads: args.threads,
    };

    if args.watch {
        anyhow::ensure!(
            !args.publish
                && !args.queue_on_failure
                && !args.api_strict
                && !args.otlp_strict
                && args.metadata_out.is_none()
                && gate_policy.min_coverage.is_none(),
            "Watch mode cannot deliver metadata or enforce coverage"
        );
        return run_watch_mode(&scan_opts, &scope, args.interval_ms, &file_cfg, &args, &org);
    }

    let (mut scan_scope, mut digest) =
        ecoscan::scope::identity(&scan_opts, pack.as_ref(), args.redact_paths)?;

    let use_sqlite = !cli_no_history && !file_cfg.no_history && !args.metadata_preview;
    let db_path = cli_db
        .or_else(|| file_cfg.history_db.map(PathBuf::from))
        .unwrap_or_else(default_db_path);

    let mut store_opt = if use_sqlite {
        HistoryStore::open(&db_path).ok()
    } else {
        None
    };

    let (mut report, cache_metrics) = if args.no_cache {
        run_scan_with_cache(&scan_opts, &scope, None)?
    } else {
        let cache_ref: Option<&mut dyn ScanCacheBackend> =
            store_opt.as_mut().map(|s| s as &mut dyn ScanCacheBackend);
        run_scan_with_cache(&scan_opts, &scope, cache_ref)?
    };

    let coverage = &report.coverage;
    if coverage.unreadable + coverage.oversized > 0 {
        if scan_scope == "repository" {
            scan_scope = "incomplete".into();
        }
        digest = ecoscan::cache::sha256_hex(format!("incomplete:{digest}").as_bytes());
    }
    snapshot.digest = Some(digest.clone());
    let empty = report.files_scanned == 0;
    if args.coverage || empty {
        let c = &report.coverage;
        eprintln!("{}Coverage {:.2}% ({}/{}), unsupported {}, unreadable {}, binary/non-UTF8 {}, oversized {}",if empty {"Not analyzed. "}else{""},c.percent,report.files_scanned,c.discovered,c.unsupported,c.unreadable,c.binary,c.oversized);
    }
    if let Some(ref save_path) = args.save_baseline {
        anyhow::ensure!(!empty, "Cannot save an empty baseline");
        let mut base = build_baseline(&report);
        base.scope_digest = Some(digest.clone());
        fs::write(save_path, serde_json::to_string_pretty(&base)?)?;
    }

    let profile = scan_profile(&args, &file_cfg.carbon)?;
    let measurement = if args.measurement.is_some() || (args.carbon && profile.is_none()) {
        anyhow::ensure!(
            !empty
                && matches!(scope, ScanScope::Full)
                && !args.metadata_preview
                && matches!(
                    args.format,
                    OutputFormat::Json | OutputFormat::Terminal | OutputFormat::Detailed
                ),
            "A measurement requires a nonempty full scan with terminal or JSON output"
        );
        let value = ecoscan::measure::run(ecoscan::measure::Args {
            input: args.measurement.clone(),
            uncertainty: false,
            operations: false,
            save: None,
        })?;
        anyhow::ensure!(
            gate_policy.max_sci_g_per_1k_req.is_none()
                || value["sci_g_per_1k_requests"].is_number(),
            "--max-sci requires the requests unit and positive completed work"
        );
        Some(value)
    } else {
        None
    };
    let carbon_estimate = profile
        .as_ref()
        .filter(|_| !empty)
        .map(|p| estimate_carbon_impact(&report, p));
    let is_partial_scope = !matches!(scope, ScanScope::Full);

    // When --no-history is active alongside --fail-on-regression, inspect existing SQLite
    // baselines read-only (never creating a new DB or writing new scan rows).
    let regression_lookup_store = if store_opt.is_none()
        && args.baseline.is_none()
        && gate_policy.fail_on_regression
        && db_path.exists()
    {
        HistoryStore::open(&db_path).ok()
    } else {
        None
    };
    let delta_store = store_opt.as_ref().or(regression_lookup_store.as_ref());

    // Determine score_delta and new_findings count BEFORE saving (from --baseline or SQLite prior scan).
    // For partial git-diff scans (--staged/--changed/--since), omit score_delta from regression gating
    // because per-file issue density differs from full-repository density; fail on new_findings > 0 instead.
    let (raw_score_delta, new_findings_cnt) = if let Some(ref base_path) = args.baseline {
        let raw = fs::read_to_string(base_path)
            .with_context(|| format!("Failed to read baseline file {}", base_path.display()))?;
        let base: BaselineFile = serde_json::from_str(&raw)
            .with_context(|| format!("Invalid baseline JSON in {}", base_path.display()))?;
        anyhow::ensure!(
            base.scope_digest.as_deref().is_none_or(|d| d == digest),
            "Baseline and current rule or path scope differ"
        );
        let (new_cnt, _) = compare_against_baseline(&report, &base);
        let s_delta = ((report.eco_score - base.eco_score) * 10.0).round() / 10.0;
        (Some(s_delta), Some(new_cnt))
    } else if let Some(store) = delta_store {
        let mut prior = store.preview_scoped_delta(&report, Some(&digest))?;
        // A changed-files gate can compare additions against the matching full
        // ruleset even when the developer excludes generated files locally.
        if prior.is_none() && is_partial_scope && !args.exclude.is_empty() {
            let old = scan_opts.exclude_globs.clone();
            let full = &mut scan_opts;
            full.exclude_globs
                .truncate(full.exclude_globs.len() - args.exclude.len());
            let (_, full_digest) =
                ecoscan::scope::identity(full, pack.as_ref(), args.redact_paths)?;
            prior = store.preview_scoped_delta(&report, Some(&full_digest))?;
            scan_opts.exclude_globs = old;
        }
        match prior {
            Some(d) => (Some(d.score_delta), Some(d.new_findings)),
            _ => (None, None),
        }
    } else {
        (None, None)
    };
    let score_delta = if is_partial_scope {
        None
    } else {
        raw_score_delta
    };

    let mut quality_gate = evaluate_quality_gate(
        &report,
        &gate_policy,
        carbon_estimate
            .as_ref()
            .map(|c| c.baseline_sci_g_per_1k_req)
            .or_else(|| measurement.as_ref()?.get("sci_g_per_1k_requests")?.as_f64()),
        score_delta,
        new_findings_cnt,
    );

    if !is_partial_scope || args.affected {
        ecoscan::components::gates(
            &scan_opts.filter.components,
            &report.coverage.components,
            &mut quality_gate,
        );
    }
    if !is_partial_scope {
        if let Some(store) = store_opt.as_ref() {
            store.previous_components(&report.root, &digest, &mut report.coverage.components)?;
        }
    }
    if args.coverage {
        for c in &report.coverage.components {
            eprintln!(
                "Component {} ({}) {} files, {} issues, score {:.1}",
                c.path,
                c.owner.as_deref().unwrap_or("unassigned"),
                c.files,
                c.findings,
                c.score
            );
        }
    }
    let history_outcome = if !is_partial_scope && !empty {
        if let Some(ref mut store) = store_opt {
            match store.record_scan_full(
                &report,
                &snapshot,
                carbon_estimate.as_ref(),
                Some(&project_profile),
                Some(&org),
                Some(&quality_gate),
                measurement.as_ref(),
            ) {
                Ok(outcome) => Some(outcome),
                Err(err) => {
                    eprintln!(
                        "Warning: could not persist scan history to {}: {err:#}",
                        db_path.display()
                    );
                    None
                }
            }
        } else {
            None
        }
    } else {
        None
    };

    let trend_rows = store_opt
        .as_ref()
        .and_then(|s| {
            s.list_scans(Some(&args.path.display().to_string()), 20)
                .ok()
        })
        .unwrap_or_default();

    let html_target = cli_html.or_else(|| {
        if args.format == OutputFormat::Html {
            Some(PathBuf::from("ecoscan-report.html"))
        } else {
            None
        }
    });

    let envelope = EnrichedScanEnvelope {
        report,
        organization: org,
        project: project_profile,
        quality_gate,
        carbon: carbon_estimate,
        measurement,
        history: history_outcome,
    };

    let metadata = || {
        let mut payload = ecoscan::api_client::build_ingest_scan_payload(&envelope);
        payload.scan_scope = Some(scan_scope.clone());
        payload.ruleset_version = Some(digest.clone());
        if let Some(p) = &pack {
            payload.rule_ids = Some(p.rule_ids.clone());
            payload.rule_pack_version = Some(p.version.clone());
        }
        if args.redact_paths {
            for f in &mut payload.findings {
                f.file_path = format!(
                    "file-{}",
                    &ecoscan::cache::sha256_hex(f.file_path.as_bytes())[..16]
                );
            }
        }
        if args.redact_git {
            payload.git_commit = None;
            if let Some(default) = &payload.default_branch {
                let primary = default.trim() == payload.git_branch;
                payload.default_branch = Some("redacted".into());
                payload.git_branch = if primary {
                    "redacted"
                } else {
                    "redacted-other"
                }
                .into();
            } else {
                payload.git_branch = "redacted".into();
            }
        }
        payload
    };
    if args.metadata_preview {
        anyhow::ensure!(
            !empty && !is_partial_scope,
            "Preview requires a non-empty full scan"
        );
        let json = serde_json::to_string_pretty(&metadata())?;
        if let Some(path) = args.metadata_out {
            fs::write(path, &json)?;
        }
        println!("{json}");
        if envelope.quality_gate.configured && !envelope.quality_gate.passed {
            process::exit(1)
        }
        return Ok(());
    }
    if args.format == OutputFormat::Html {
        if let Some(ref html_path) = html_target {
            write_html_report_enriched(
                &envelope.report,
                html_path,
                Some(&envelope.project),
                Some(&envelope.organization),
                Some(&envelope.quality_gate),
                Some(&trend_rows),
                envelope.carbon.as_ref(),
                envelope.history.as_ref(),
            )?;
            println!(
                "HTML sustainability report written to {}",
                html_path.display()
            );
        }
    } else {
        emit_enriched_report_with_top(&envelope, args.format, args.carbon, args.top)?;
        if let Some(ref html_path) = html_target {
            write_html_report_enriched(
                &envelope.report,
                html_path,
                Some(&envelope.project),
                Some(&envelope.organization),
                Some(&envelope.quality_gate),
                Some(&trend_rows),
                envelope.carbon.as_ref(),
                envelope.history.as_ref(),
            )?;
            if matches!(
                args.format,
                OutputFormat::Terminal | OutputFormat::Detailed | OutputFormat::Compact
            ) {
                println!(
                    "HTML sustainability report written to {}",
                    html_path.display()
                );
            } else {
                eprintln!(
                    "HTML sustainability report written to {}",
                    html_path.display()
                );
            }
        }
    }

    if let Some(ref outcome) = envelope.history {
        if args.format == OutputFormat::Html {
            print_history_saved_notice(outcome);
        }
    }

    if cache_metrics.cache_hits > 0
        && matches!(args.format, OutputFormat::Terminal | OutputFormat::Detailed)
    {
        println!(
            "Incremental Cache : {} hit(s), {} refreshed in {}ms",
            cache_metrics.cache_hits, cache_metrics.cache_misses, envelope.report.duration_ms
        );
    }

    if empty || is_partial_scope {
        if args.async_upload
            || args.publish
            || args.queue_on_failure
            || args.metadata_out.is_some()
            || args.api_strict
            || args.otlp_strict
        {
            anyhow::bail!("Repository metadata requires a non-empty full scan");
        }
        if resolve_api_url(args.api_url.as_deref()).is_some()
            || resolve_otlp_endpoint(args.otlp.as_deref()).is_some()
        {
            eprintln!("Skipping repository telemetry for partial or empty scan");
        }
    } else {
        if let Some(endpoint) = resolve_otlp_endpoint(args.otlp.as_deref()) {
            let headers = parse_otlp_headers(&args.otlp_headers);
            let otlp_payload = build_otlp_metrics_from_envelope(&envelope);
            match push_otlp_metrics(&endpoint, &headers, &otlp_payload) {
                Ok(code) => {
                    if matches!(args.format, OutputFormat::Terminal | OutputFormat::Detailed) {
                        println!("OTLP Metrics pushed cleanly to {endpoint} (HTTP {code})");
                    } else {
                        eprintln!("OTLP Metrics pushed cleanly to {endpoint} (HTTP {code})");
                    }
                }
                Err(err) => {
                    if args.otlp_strict {
                        return Err(err);
                    }
                    eprintln!("Warning: OTLP push failed: {err:#}");
                }
            }
        }

        let api_url = resolve_api_url(args.api_url.as_deref());
        if args.metadata_out.is_some() || api_url.is_some() {
            let payload = metadata();
            if let Some(path) = &args.metadata_out {
                fs::write(path, serde_json::to_vec_pretty(&payload)?)?;
            }
            if let Some(api_base) = api_url {
                let token = resolve_api_token(args.api_token.as_deref());
                let ca_cert = args.api_ca_cert.as_deref();
                let result = if args.async_upload {
                    ecoscan::api_client::enqueue(&api_base, token.as_deref(), ca_cert, &payload)
                        .map(|job| {
                            eprintln!("Queued scan job {job}");
                            202
                        })
                } else {
                    publish_payload(&api_base, token.as_deref(), ca_cert, &payload)
                };
                match result {
                    Err(e) if args.async_upload => return Err(e),
                    Ok(code) => {
                        if matches!(args.format, OutputFormat::Terminal | OutputFormat::Detailed) {
                            println!("Scan telemetry uploaded cleanly to {api_base} (HTTP {code})");
                        } else {
                            eprintln!(
                                "Scan telemetry uploaded cleanly to {api_base} (HTTP {code})"
                            );
                        }
                    }
                    Err(err) => {
                        if args.queue_on_failure
                            && err.is::<ecoscan::api_client::TransientDelivery>()
                        {
                            outbox(args.queue_dir.clone())?.enqueue(&api_base, &payload)?;
                            eprintln!("Queued delivery {}", payload.scan_id);
                        }
                        if args.api_strict {
                            return Err(err);
                        }
                        eprintln!("Warning: Ecoscan API upload failed: {err:#}");
                    }
                }
            }
        }
    }
    if envelope.quality_gate.configured && !envelope.quality_gate.passed {
        process::exit(1);
    }

    Ok(())
}

fn cmd_fix(args: FixArgs, cli_ignore: &[String], cli_rules: &[String]) -> Result<()> {
    let file_cfg = ConfigFile::load_from_dir(&args.path).unwrap_or_default();
    let (filter, _) = build_filter_and_snapshot(&FilterInputs {
        file_cfg: &file_cfg,
        languages: &args.languages,
        statuses: &[],
        sources: &[],
        min_severity: None,
        include_deprecated: file_cfg.include_deprecated,
        exclude_rules: &[],
        cli_ignore,
        cli_rules,
    })?;
    let scope = resolve_scan_scope(args.staged, args.changed, args.since.as_deref());
    let opts = ScanOptions {
        root: args.path,
        filter: filter.clone(),
        exclude_globs: file_cfg.exclude_paths,
        respect_ignore: true,
        threads: None,
    };
    let candidates = collect_candidate_files(&opts.root, &opts, &scope)?;
    let mut results = Vec::new();
    for (file, lang) in candidates {
        if let Some(summary) = fixer::fix_file(&file, lang, &filter, args.dry_run)? {
            results.push(summary);
        }
    }
    print_fix_summary(&results, args.dry_run);
    Ok(())
}

fn cmd_completions(args: CompletionsArgs) -> Result<()> {
    let mut cmd = Cli::command();
    let shell = match args.shell {
        CompletionShell::Bash => Shell::Bash,
        CompletionShell::Zsh => Shell::Zsh,
        CompletionShell::Fish => Shell::Fish,
        CompletionShell::PowerShell => Shell::PowerShell,
        CompletionShell::Elvish => Shell::Elvish,
    };
    generate(shell, &mut cmd, "ecoscan", &mut io::stdout());
    Ok(())
}

fn scan_profile(
    args: &ScanArgs,
    cfg: &ecoscan::config::CarbonConfig,
) -> Result<Option<DeploymentProfile>> {
    if args.measurement.is_some() {
        return Ok(None);
    }
    let name = args.profile.as_deref().or(cfg.profile.as_deref());
    let Some(name) = name else {
        anyhow::ensure!(args.instance.is_none() && args.grid_json.is_none() && args.grid_intensity.is_none()
            && args.monthly_requests.is_none() && cfg.instance.is_none() && cfg.grid_json.is_none() && cfg.grid_intensity.is_none()
            && cfg.pue.is_none() && cfg.monthly_requests.is_none() && cfg.monthly_payload_gb.is_none(),
            "Annual overrides need an explicit --profile or [carbon].profile. Use measure for a specific deployment");
        anyhow::ensure!(
            !args.watch || !args.carbon,
            "Watch requires a profile for annual estimates"
        );
        return Ok(None);
    };
    let mut p = DeploymentProfile::from_preset(name)?;
    if let Some(v) = cfg.pue {
        p.pue = v
    }
    if let Some(v) = args.monthly_requests.or(cfg.monthly_requests) {
        p.monthly_requests = v
    }
    if let Some(v) = cfg.monthly_payload_gb {
        p.monthly_payload_gb = v
    }
    apply_carbon_overrides(
        &mut p,
        args.instance.as_deref().or(cfg.instance.as_deref()),
        args.grid_intensity.or(cfg.grid_intensity),
        args.grid_json.as_deref().or(cfg.grid_json.as_deref()),
    )?;
    ecoscan::sci::validate(&p)?;
    Ok(Some(p))
}

fn apply_carbon_overrides(
    profile: &mut DeploymentProfile,
    instance: Option<&str>,
    grid_intensity: Option<f64>,
    grid_json: Option<&Path>,
) -> Result<()> {
    if let Some(sku) = instance {
        profile.apply_instance(sku)?;
    }
    anyhow::ensure!(
        grid_json.is_none() || grid_intensity.is_none(),
        "Specify a numeric intensity or a grid snapshot, not both"
    );
    if let Some(json_path) = grid_json {
        profile.grid_source = Some("grid-json".into());
        let raw = fs::read_to_string(json_path)
            .with_context(|| format!("Failed to read grid JSON {}", json_path.display()))?;
        let Some((ci, zone)) = parse_electricity_maps_json(&raw) else {
            anyhow::bail!(
                "Could not find `carbonIntensity` field in {}",
                json_path.display()
            );
        };
        let snapshot: serde_json::Value = serde_json::from_str(&raw)?;
        profile.grid_observed_at = snapshot
            .get("datetime")
            .or_else(|| snapshot.pointer("/data/datetime"))
            .map(|v| serde_json::from_value(v.clone()))
            .transpose()?;
        profile.carbon_intensity_g_kwh = ci;
        if let Some(z) = zone {
            profile.grid_region = format!("{z} (Grid JSON)");
        }
    }
    if let Some(ci) = grid_intensity {
        profile.grid_source = Some("operator-override".into());
        profile.carbon_intensity_g_kwh = ci;
    }
    Ok(())
}

fn watch_snapshot(opts: &ScanOptions, scope: &ScanScope) -> Result<Vec<(PathBuf, u64, u128)>> {
    let files = collect_candidate_files(&opts.root, opts, scope)?;
    let mut snap = Vec::with_capacity(files.len());
    for (p, _) in files {
        let meta = fs::metadata(&p).ok();
        let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let mtime = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        snap.push((p, len, mtime));
    }
    snap.sort();
    Ok(snap)
}

fn pause_watch_tick(interval_ms: u64) {
    let dur = Duration::from_millis(interval_ms.max(250));
    std::thread::sleep(dur);
}

fn run_watch_mode(
    opts: &ScanOptions,
    scope: &ScanScope,
    interval_ms: u64,
    file_cfg: &ConfigFile,
    args: &ScanArgs,
    org: &OrgMetadata,
) -> Result<()> {
    let mut prev_snap = watch_snapshot(opts, scope)?;
    let prof = scan_profile(args, &file_cfg.carbon)?;
    let mut mem_cache = InMemoryScanCache::default();
    let emit_watch = |report: ecoscan::model::ScanReport| -> Result<(f64, usize, f64)> {
        let project = detect_project_profile(&opts.root);
        let carbon = prof
            .as_ref()
            .filter(|_| report.files_scanned > 0)
            .map(|p| estimate_carbon_impact(&report, p));
        let score = report.eco_score;
        let issues = report.issues.len();
        let waste_kwh = carbon.as_ref().map_or(0., |c| c.kwh_saved_year);
        let env = EnrichedScanEnvelope {
            report,
            organization: org.clone(),
            project,
            quality_gate: Default::default(),
            carbon,
            measurement: None,
            history: None,
        };
        emit_enriched_report_with_top(&env, OutputFormat::Terminal, false, args.top)?;
        Ok((score, issues, waste_kwh))
    };

    let (init_report, _) = run_scan_with_cache(
        opts,
        scope,
        if args.no_cache {
            None
        } else {
            Some(&mut mem_cache)
        },
    )?;
    let (mut prev_score, mut prev_issues, mut prev_waste) = emit_watch(init_report)?;
    println!(
        "Watching {} every {}ms (Ctrl+C to exit)...",
        opts.root.display(),
        interval_ms.max(250)
    );

    loop {
        pause_watch_tick(interval_ms);
        let next_snap = watch_snapshot(opts, scope)?;
        if next_snap != prev_snap {
            prev_snap = next_snap;
            // ecoscan-ignore CALLGRAPH-N1: interactive watch tick dispatches full scan backed by InMemoryScanCache
            let (next_report, metrics) = run_scan_with_cache(
                opts,
                scope,
                if args.no_cache {
                    None
                } else {
                    Some(&mut mem_cache)
                },
            )?;
            let (score, issues, waste_kwh) = emit_watch(next_report)?;
            let delta_score = ((score - prev_score) * 10.0).round() / 10.0;
            let delta_issues = issues as isize - prev_issues as isize;
            let delta_waste = ((waste_kwh - prev_waste) * 10.0).round() / 10.0;
            prev_score = score;
            prev_issues = issues;
            prev_waste = waste_kwh;
            if prof.is_none() {
                println!("Watch delta: Eco-Score {delta_score:+.1} | Issues {delta_issues:+}");
                continue;
            }
            println!(
                "Watch delta: Eco-Score {:+.1} | Issues {:+} | Energy Waste {:+.1} kWh/yr (cache: {} hits / {} refreshed) — waiting...",
                delta_score, delta_issues, delta_waste, metrics.cache_hits, metrics.cache_misses
            );
        }
    }
}

fn cmd_audit(args: AuditArgs) -> Result<()> {
    let rep = audit_project_dependencies(&args.path, args.carbon_intensity)?;
    if args.format.eq_ignore_ascii_case("json") {
        println!("{}", serde_json::to_string_pretty(&rep)?);
    } else {
        print_audit_report(&rep);
    }
    let failed_bundle = args
        .max_bundle_kb
        .is_some_and(|cap| rep.estimated_js_bundle_kb > cap);
    let failed_dupes = args
        .max_dupes
        .is_some_and(|cap| rep.duplicate_packages.len() > cap);
    if failed_bundle || failed_dupes {
        process::exit(1);
    }
    Ok(())
}

fn cmd_correlate(args: CorrelateArgs, cli_db: Option<PathBuf>) -> Result<()> {
    let raw = fs::read_to_string(&args.file)
        .with_context(|| format!("Failed to read telemetry file {}", args.file.display()))?;
    let now_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let now_ts = format!("{now_unix}");

    let provider = match args.source {
        TelemetrySourceArg::Kepler => TelemetrySourceKind::Kepler,
        TelemetrySourceArg::Scaphandre => TelemetrySourceKind::Scaphandre,
        TelemetrySourceArg::Codecarbon => TelemetrySourceKind::CodeCarbon,
        TelemetrySourceArg::Powerjoular => TelemetrySourceKind::PowerJoular,
    };

    let mut samples = if provider == TelemetrySourceKind::CodeCarbon {
        parse_codecarbon_csv(&raw, &now_ts)?
    } else {
        parse_prometheus_watt_lines(&raw, provider, &now_ts)
    };

    let db_path = resolve_db_path(cli_db, None);
    let mut store = HistoryStore::open(&db_path)?;
    anyhow::ensure!(!samples.is_empty(),"No valid watt gauges or CodeCarbon readings. Joule counters need timed readings via measure");
    let target_scan_id = args.scan_id;
    let latest_est_kwh = if let Some(id) = target_scan_id {
        store
            .find_scan_summary(&id.to_string())?
            .context("Scan not found")?
            .est_kwh_year
    } else {
        None
    };

    for s in &mut samples {
        s.scan_id = target_scan_id;
    }
    store.record_telemetry_samples(&samples)?;

    let cal = compute_calibration_report(&samples, latest_est_kwh);
    if args.format.eq_ignore_ascii_case("json") {
        if args.calibrate {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "samples": samples,
                    "calibration": cal
                }))?
            );
        } else {
            println!("{}", serde_json::to_string_pretty(&samples)?);
        }
    } else {
        print_correlate_summary(&samples, latest_est_kwh);
        if args.calibrate {
            if let Some(ref c) = cal {
                print_telemetry_calibration_report(c);
            }
        }
    }
    Ok(())
}

fn cmd_serve(args: ServeArgs, cli_db: Option<PathBuf>, org: OrgMetadata) -> Result<()> {
    let db_path = resolve_db_path(cli_db, args.project.as_deref());
    serve_dashboard(
        &db_path,
        &args.host,
        args.port,
        org.org.as_deref(),
        org.team.as_deref(),
        args.project.as_deref(),
    )
}

fn cmd_export(args: ExportArgs, cli_db: Option<PathBuf>, org: OrgMetadata) -> Result<()> {
    let db_path = resolve_db_path(cli_db, args.project.as_deref());
    let store = HistoryStore::open(&db_path)?;
    let payload = store.export_dashboard_payload(
        args.project.as_deref(),
        org.org.as_deref(),
        org.team.as_deref(),
        args.limit,
    )?;

    if let Some(endpoint) = resolve_otlp_endpoint(args.otlp.as_deref()) {
        let headers = parse_otlp_headers(&args.otlp_headers);
        let otlp = build_otlp_metrics_from_dashboard(&payload);
        let code = push_otlp_metrics(&endpoint, &headers, &otlp)?;
        println!(
            "Pushed {} fleet scan metric record(s) to OTLP {endpoint} (HTTP {code})",
            payload.total_scans
        );
        return Ok(());
    }

    let rendered = if args.format.eq_ignore_ascii_case("otlp") {
        serde_json::to_string_pretty(&build_otlp_metrics_from_dashboard(&payload))?
    } else {
        serde_json::to_string_pretty(&payload)?
    };
    if let Some(out_path) = args.out {
        fs::write(&out_path, rendered)?;
        println!(
            "Exported {} scan record(s) to {}",
            payload.total_scans,
            out_path.display()
        );
    } else {
        println!("{rendered}");
    }
    Ok(())
}

fn cmd_estimate(args: EstimateArgs, cli_ignore: &[String], cli_rules: &[String]) -> Result<()> {
    let file_cfg = ConfigFile::load_checked(&args.path)?;
    let (filter, _) = build_filter_and_snapshot(&FilterInputs {
        file_cfg: &file_cfg,
        languages: &[],
        statuses: &[],
        sources: &[],
        min_severity: None,
        include_deprecated: file_cfg.include_deprecated,
        exclude_rules: &[],
        cli_ignore,
        cli_rules,
    })?;

    let report = run_scan_with_scope(
        &ScanOptions {
            root: args.path,
            filter,
            exclude_globs: file_cfg.exclude_paths,
            respect_ignore: true,
            threads: None,
        },
        &ScanScope::Full,
    )?;

    let mut profile = scan_profile(
        &ScanArgs {
            profile: args.profile,
            instance: args.instance,
            grid_intensity: args.carbon_intensity,
            grid_json: args.grid_json,
            monthly_requests: args.monthly_requests,
            ..Default::default()
        },
        &file_cfg.carbon,
    )?
    .context("Choose a scenario with --profile or run ecoscan measure")?;
    if let Some(v) = args.cpu_util {
        profile.cpu_util_pct = v;
    }
    if let Some(v) = args.min_watts {
        profile.min_watts = v;
    }
    if let Some(v) = args.max_watts {
        profile.max_watts = v;
    }
    if let Some(v) = args.ram_gb {
        profile.ram_gb = v;
    }
    if let Some(v) = args.pue {
        profile.pue = v;
    }
    if let Some(v) = args.freq_ratio {
        profile.freq_ratio = v;
    }
    if let Some(v) = args.io_bound {
        profile.io_bound_fraction = v;
    }
    if let Some(v) = args.monthly_payload_gb {
        profile.monthly_payload_gb = v;
    }

    ecoscan::sci::validate(&profile)?;
    let estimate = estimate_carbon_impact(&report, &profile);
    if args.format.eq_ignore_ascii_case("json") {
        println!("{}", serde_json::to_string_pretty(&estimate)?);
    } else {
        print_carbon_estimate_report(&estimate);
    }
    Ok(())
}

fn resolve_db_path(cli_db: Option<PathBuf>, project_hint: Option<&str>) -> PathBuf {
    if let Some(explicit) = cli_db {
        return explicit;
    }
    let dir = project_hint
        .map(Path::new)
        .unwrap_or_else(|| Path::new("."));
    if let Some(cfg) = ConfigFile::load_from_dir(dir) {
        if let Some(db) = cfg.history_db {
            return PathBuf::from(db);
        }
    }
    default_db_path()
}

fn cmd_history(
    args: HistoryArgs,
    cli_db: Option<PathBuf>,
    cli_html: Option<PathBuf>,
    org: OrgMetadata,
) -> Result<()> {
    let db_path = resolve_db_path(cli_db, args.project.as_deref());
    let mut store = HistoryStore::open(&db_path)?;

    if args.clear_cache {
        let target_root = args.project.as_deref().map(Path::new).map(|p| {
            ecoscan::storage::resolve_canonical_root(p)
                .display()
                .to_string()
        });
        let removed = store.clear_file_cache(target_root.as_deref())?;
        if args.format == OutputFormat::Json {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "cleared_cache_entries": removed,
                    "db": db_path.display().to_string(),
                }))?
            );
        } else {
            println!(
                "Cleared {removed} cached file entry(ies) from {}",
                db_path.display()
            );
        }
        return Ok(());
    }

    if args.clear && args.prune {
        let cleared = store.clear_history(args.project.as_deref(), args.keep)?;
        let mut prune_rep =
            store.prune_history(args.project.as_deref(), None, args.older_than_days, true)?;
        prune_rep.deleted_scans += cleared;
        if args.format == OutputFormat::Json {
            println!("{}", serde_json::to_string_pretty(&prune_rep)?);
        } else {
            print_history_prune(&prune_rep);
        }
        return Ok(());
    }

    if args.prune {
        let prune_rep = store.prune_history(
            args.project.as_deref(),
            args.keep,
            args.older_than_days,
            true,
        )?;
        if args.format == OutputFormat::Json {
            println!("{}", serde_json::to_string_pretty(&prune_rep)?);
        } else {
            print_history_prune(&prune_rep);
        }
        return Ok(());
    }

    if args.clear {
        let removed = store.clear_history(args.project.as_deref(), args.keep)?;
        if args.format == OutputFormat::Json {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "cleared_scans": removed,
                    "db": db_path.display().to_string(),
                }))?
            );
        } else {
            println!(
                "Cleared {removed} scan record(s) from {}",
                db_path.display()
            );
        }
        return Ok(());
    }

    if let Some(scan_ref) = args.show {
        let Some((summary, report)) = store.load_scan_report(&scan_ref)? else {
            anyhow::bail!(
                "No stored scan found matching '{}' in {}",
                scan_ref,
                db_path.display()
            );
        };
        let trend_rows = store.list_scans_filtered(
            Some(&summary.canonical_root),
            org.org.as_deref(),
            org.team.as_deref(),
            20,
        )?;
        let (replay_carbon, measurement) = store.saved_carbon(summary.id)?;
        if replay_carbon.is_none() && summary.est_kwh_year.is_some() {
            eprintln!("Legacy scan lacks original model inputs. Skipping reconstruction.");
        }
        let replay_org = OrgMetadata {
            org: summary.org_name,
            team: summary.team_name,
            service: summary.service_name,
            environment: summary.environment,
        };
        let replay_project = ecoscan::model::ProjectProfile {
            project_name: summary.project_name,
            repo_name: None,
            git_branch: summary.git_branch,
            git_commit: summary.git_commit,
            git_dirty: summary.git_dirty,
            detected_files_count: summary.files_scanned,
            project_type: summary.project_type.unwrap_or_default(),
            ..Default::default()
        };
        if let Some(html_path) = cli_html {
            write_html_report_enriched(
                &report,
                &html_path,
                Some(&replay_project),
                Some(&replay_org),
                None,
                Some(&trend_rows),
                replay_carbon.as_ref(),
                None,
            )?;
            println!(
                "HTML sustainability report exported from SQLite scan '{scan_ref}' to {}",
                html_path.display()
            );
            if args.format == OutputFormat::Html {
                return Ok(());
            }
        }
        let env = EnrichedScanEnvelope {
            report,
            organization: replay_org,
            project: replay_project,
            quality_gate: Default::default(),
            carbon: replay_carbon,
            measurement,
            history: None,
        };
        emit_enriched_report_with_top(&env, args.format, false, None)?;
        return Ok(());
    }

    let scans = store.list_scans_filtered(
        args.project.as_deref(),
        org.org.as_deref(),
        org.team.as_deref(),
        args.limit,
    )?;
    if args.format == OutputFormat::Json {
        println!("{}", serde_json::to_string_pretty(&scans)?);
    } else {
        print_history_table(&scans, &db_path);
    }
    Ok(())
}

fn cmd_stats(args: StatsArgs, cli_db: Option<PathBuf>, org: OrgMetadata) -> Result<()> {
    let db_path = resolve_db_path(cli_db, args.project.as_deref());
    let store = HistoryStore::open(&db_path)?;
    let stats = store.compute_stats_filtered(
        args.project.as_deref(),
        org.org.as_deref(),
        org.team.as_deref(),
        Some(args.last),
    )?;

    if args.format.eq_ignore_ascii_case("json") {
        println!("{}", serde_json::to_string_pretty(&stats)?);
    } else {
        print_stats_dashboard(&stats, &db_path);
    }
    Ok(())
}

fn cmd_diff(args: DiffArgs, cli_db: Option<PathBuf>) -> Result<()> {
    let db_path = resolve_db_path(cli_db, args.project.as_deref());
    let store = HistoryStore::open(&db_path)?;
    let diff_opt = store.diff_scans(
        args.base.as_deref(),
        args.head.as_deref(),
        args.project.as_deref(),
    )?;

    let Some(diff) = diff_opt else {
        anyhow::bail!(
            "At least two scans are needed in {} to compute a diff. Run `ecoscan scan` first.",
            db_path.display()
        );
    };

    if args.format.eq_ignore_ascii_case("json") {
        println!("{}", serde_json::to_string_pretty(&diff)?);
    } else {
        print_diff_report(&diff);
    }
    Ok(())
}

fn cmd_rules(args: RulesArgs) -> Result<()> {
    use ecoscan::cli::RuleAction;
    if let Some(action) = args.action {
        match action {
            RuleAction::Ranges { rule_id, samples } => {
                let report = ecoscan::ranges::report(rule_id.as_deref(), samples.as_deref())?;
                serde_json::to_writer_pretty(io::stdout().lock(), &report)?;
                println!();
            }
            RuleAction::Verify => {
                ecoscan::review::verify()?;
                let coverage = ecoscan::review::coverage();
                println!(
                    "Verified {} catalog entries, {} distinct rule IDs and {} native example pairs",
                    coverage["entries"], coverage["distinct"], coverage["paired_examples"]
                );
            }
            RuleAction::Coverage => println!("{}", ecoscan::review::coverage()),
            RuleAction::Explain(a) => {
                anyhow::ensure!(print_explain(&a.rule_id), "Unknown rule");
                if let Some(case) = ecoscan::engine::native::CASES
                    .iter()
                    .find(|c| c.meta.id.eq_ignore_ascii_case(&a.rule_id))
                {
                    println!(
                        "Review hint {} (manual, detection precision requires labeled evidence)\nFlagged example\n{}\nCounterexample\n{}",
                        case.confidence, case.positive, case.negative
                    );
                }
            }
        }
        return Ok(());
    }
    let lang_filter = match &args.language {
        Some(l) => Some(
            Language::parse_filter(l).ok_or_else(|| anyhow::anyhow!("Unknown language: '{l}'"))?,
        ),
        None => None,
    };
    let status_filter = match &args.status {
        Some(s) => Some(
            RuleStatus::parse_filter(s).ok_or_else(|| anyhow::anyhow!("Unknown status: '{s}'"))?,
        ),
        None => None,
    };
    let source_filter = match &args.source {
        Some(s) => Some(
            RuleSource::parse_filter(s)
                .ok_or_else(|| anyhow::anyhow!("Unknown rule source: '{s}'"))?,
        ),
        None => None,
    };
    let tag_filter = args.tag.as_deref().map(|t| t.to_ascii_lowercase());

    let filtered: Vec<&RuleMetadata> = registry::all_rules()
        .iter()
        .filter(|r| {
            if let Some(lang) = lang_filter {
                if !r.languages.contains(&lang) {
                    return false;
                }
            }
            if let Some(st) = status_filter {
                if r.status != st {
                    return false;
                }
            }
            if let Some(src) = source_filter {
                if r.source != src {
                    return false;
                }
            }
            if let Some(tag) = &tag_filter {
                if !r.tags.iter().any(|t| t.to_ascii_lowercase() == *tag) {
                    return false;
                }
            }
            true
        })
        .collect();

    if args.format.eq_ignore_ascii_case("json") {
        use std::io::Write;
        let json = serde_json::to_string_pretty(&filtered)?;
        if let Err(err) = writeln!(io::stdout().lock(), "{json}") {
            if err.kind() != io::ErrorKind::BrokenPipe {
                return Err(err.into());
            }
        }
    } else {
        print_rules_table(&filtered);
    }
    Ok(())
}

fn cmd_init(args: InitArgs) -> Result<()> {
    let target = if args.path.is_dir() {
        args.path.join(".ecoscan.toml")
    } else {
        args.path
    };
    if target.exists() && !args.force {
        anyhow::bail!(
            "{} already exists (pass --force to overwrite)",
            target.display()
        );
    }
    fs::write(&target, ConfigFile::starter_toml())?;
    println!("Created starter configuration at {}", target.display());
    Ok(())
}

fn cmd_cache(args: CacheArgs, cli_db: Option<PathBuf>) -> Result<()> {
    match args.action {
        CacheAction::Stats(s) => {
            let db_path = resolve_db_path(cli_db, s.project.as_deref());
            let store = HistoryStore::open(&db_path)?;
            let stats = store.cache_stats(s.project.as_deref())?;
            if s.format.eq_ignore_ascii_case("json") {
                println!("{}", serde_json::to_string_pretty(&stats)?);
            } else {
                print_cache_stats(&stats);
            }
        }
        CacheAction::Prune(p) => {
            let db_path = resolve_db_path(cli_db, p.project.as_deref());
            let mut store = HistoryStore::open(&db_path)?;
            let default_both = p.older_than_days.is_none() && !p.missing;
            let older = if default_both {
                Some(30)
            } else {
                p.older_than_days
            };
            let remove_missing = p.missing || default_both;
            let res = store.prune_file_cache(p.project.as_deref(), older, remove_missing)?;
            if p.format.eq_ignore_ascii_case("json") {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                print_cache_prune(&res);
            }
        }
        CacheAction::Clear(c) => {
            let db_path = resolve_db_path(cli_db, c.project.as_deref());
            let mut store = HistoryStore::open(&db_path)?;
            let target_root = c.project.as_deref().map(Path::new).map(|p| {
                ecoscan::storage::resolve_canonical_root(p)
                    .display()
                    .to_string()
            });
            let removed = store.clear_file_cache(target_root.as_deref())?;
            if c.format.eq_ignore_ascii_case("json") {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "cleared_cache_entries": removed,
                        "db": db_path.display().to_string(),
                    }))?
                );
            } else {
                println!(
                    "Cleared {removed} cached file entry(ies) from {}",
                    db_path.display()
                );
            }
        }
    }
    Ok(())
}

fn cmd_bench(args: BenchArgs, cli_db: Option<PathBuf>, skip_history: bool) -> Result<()> {
    let mut profile = DeploymentProfile::from_preset(&args.profile)?;
    apply_carbon_overrides(
        &mut profile,
        args.instance.as_deref(),
        args.grid_intensity,
        args.grid_json.as_deref(),
    )?;
    let db_path = cli_db.unwrap_or_else(default_db_path);
    ecoscan::sci::validate(&profile)?;
    let opts = BenchOptions {
        command: args.command,
        iterations: args.iterations,
        warmup: args.warmup,
        profile,
        save_history: !skip_history,
        compare_last: args.compare_last,
    };
    let report = run_benchmark(&opts, &db_path)?;
    if args.format.eq_ignore_ascii_case("json") {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print_bench_report(&report);
    }
    Ok(())
}

fn cmd_compare(args: CompareArgs) -> Result<()> {
    let from_profile = args.from_profile.context("Select a baseline profile")?;
    let has_target_override = args.to_instance.is_some()
        || args.to_lang.is_some()
        || args.to_grid.is_some()
        || args.to_pue.is_some();
    anyhow::ensure!(
        args.to_profile.is_some() || has_target_override,
        "Select a target profile or target override"
    );
    let to_profile = args.to_profile.unwrap_or_else(|| from_profile.clone());
    let from_lang = parse_optional_language(args.from_lang.as_deref())?;
    let to_lang = parse_optional_language(args.to_lang.as_deref())?;

    let baseline = ScenarioSpec {
        label: format_scenario_label(&from_profile, args.from_instance.as_deref(), from_lang),
        profile: from_profile,
        instance: args.from_instance,
        grid_intensity: args.from_grid,
        pue: args.from_pue,
        cpu_util_pct: args.cpu_util,
        monthly_requests: args.monthly_requests,
        monthly_payload_gb: args.monthly_payload_gb,
        language: from_lang,
    };
    let candidate = ScenarioSpec {
        label: format_scenario_label(&to_profile, args.to_instance.as_deref(), to_lang),
        profile: to_profile,
        instance: args.to_instance,
        grid_intensity: args.to_grid,
        pue: args.to_pue,
        cpu_util_pct: args.cpu_util,
        monthly_requests: args.monthly_requests,
        monthly_payload_gb: args.monthly_payload_gb,
        language: to_lang,
    };

    let comparison = compare_deployment_scenarios(&baseline, &candidate)?;
    if args.format.eq_ignore_ascii_case("json") {
        println!("{}", serde_json::to_string_pretty(&comparison)?);
    } else {
        print_compare_report(&comparison);
    }
    Ok(())
}

fn parse_optional_language(raw: Option<&str>) -> Result<Option<Language>> {
    match raw {
        Some(name) => {
            let parsed = Language::parse_filter(name)
                .ok_or_else(|| anyhow::anyhow!("Unknown language for comparison: '{name}'"))?;
            Ok(Some(parsed))
        }
        None => Ok(None),
    }
}

fn format_scenario_label(profile: &str, instance: Option<&str>, lang: Option<Language>) -> String {
    let mut parts = vec![profile.to_string()];
    if let Some(sku) = instance {
        parts.push(sku.to_string());
    }
    if let Some(l) = lang {
        parts.push(l.display_name().to_string());
    }
    parts.join(" · ")
}

fn cmd_suppress(args: SuppressArgs, cli_rules: &[String], cli_ignore: &[String]) -> Result<()> {
    if args.config {
        let mut entries = args.patterns;
        if let Some(r) = args.rule_id {
            entries.push(r);
        }
        entries.extend(cli_rules.iter().cloned());
        entries.extend(cli_ignore.iter().cloned());
        let outcome = apply_config_suppression(&ConfigSuppressOptions {
            target: args.target,
            entries,
            dry_run: args.dry_run,
        })?;
        if args.format.eq_ignore_ascii_case("json") {
            println!("{}", serde_json::to_string_pretty(&outcome)?);
        } else {
            print_suppress_outcome(&outcome);
        }
        return Ok(());
    }

    let line = args.line.context(
        "Inline suppression requires --line <N> (or pass --config to add rules/patterns to .ecoscan.toml)",
    )?;
    let rule_id = args
        .rule_id
        .or_else(|| cli_rules.first().cloned())
        .context("Specify a rule ID via -r/--rule <RULE_ID> or --rule-id <RULE_ID>")?;
    let outcome = apply_inline_suppression(&InlineSuppressOptions {
        file: args.target,
        line,
        rule_id,
        reason: args.reason,
        dry_run: args.dry_run,
    })?;
    if args.format.eq_ignore_ascii_case("json") {
        println!("{}", serde_json::to_string_pretty(&outcome)?);
    } else {
        print_suppress_outcome(&outcome);
    }
    Ok(())
}

fn cmd_upgrade(args: UpgradeArgs) -> Result<()> {
    let mut opts = ecoscan::upgrade::UpgradeOptions {
        target_version: args.tag.or(args.target),
        archive: args.archive,
        checksum: args.checksum,
        install_path: args.install_path,
        check_only: args.check,
        force: args.yes,
        ..Default::default()
    };
    if let Some(repo) = args.repo {
        opts.repo = repo;
    }
    if let Some(url) = args.release_url {
        opts.release_url = Some(url);
    }
    let report = ecoscan::upgrade::run_upgrade(&opts)?;
    if args.format.eq_ignore_ascii_case("json") {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print_upgrade_report(&report);
    }
    Ok(())
}
