//! Idempotent enterprise demo & Pact verification seeder (`SEED_DEMO_DATA=true`).
//!
//! Populates 28 engineering teams (with ID 1 `Green FinOps Squad`), 60 repositories
//! (including `acme/carbon-telemetry-ingest` and `acme/payment-gateway`), realistic
//! findings, GCP region profiles, and Argon2id demo credentials matching the dashboard
//! Pact consumer contract (`EcoScanWeb-EcoScanAPI.json`).

use crate::domain::models::{
    EcoGrade, OffendingFile, OffendingRule, ScanComparison, SeverityLevel, SustainabilityFinding,
    TeamMember,
};
use crate::domain::scoring::{
    calculate_real_world_impact, calculate_waste_cost_usd, compute_eco_grade, derive_gate_status,
    evaluate_quality_gate, round1,
};
use crate::domain::validation::sanitize_slug;
use crate::infrastructure::auth::PasswordAndJwtManager;
use crate::infrastructure::db::DatabasePools;
use crate::infrastructure::postgres_repo::{build_synthetic_trends, PostgresTelemetryRepo};
use anyhow::Result;
use serde_json::Value;
use tracing::info;

struct SeedTeamDef {
    name: &'static str,
    lead: &'static str,
    space: &'static str,
    bu: &'static str,
    languages: &'static [&'static str],
    repos: &'static [StaticSeedRepoDef],
}

struct StaticSeedRepoDef {
    name: &'static str,
    lang: &'static str,
    sec_lang: &'static str,
    monorepo: bool,
    region: &'static str,
    pue: f64,
    score: f64,
    total_kwh: i32,
    waste_kwh: i32,
    co2: f64,
    sci: f64,
    edr: f64,
    crit: i32,
    high: i32,
    med: i32,
    low: i32,
}

struct SeedRepoDef {
    name: String,
    lang: &'static str,
    sec_lang: &'static str,
    monorepo: bool,
    region: &'static str,
    pue: f64,
    score: f64,
    total_kwh: i32,
    waste_kwh: i32,
    co2: f64,
    sci: f64,
    edr: f64,
    crit: i32,
    high: i32,
    med: i32,
    low: i32,
}

impl From<&StaticSeedRepoDef> for SeedRepoDef {
    fn from(s: &StaticSeedRepoDef) -> Self {
        Self {
            name: s.name.to_string(),
            lang: s.lang,
            sec_lang: s.sec_lang,
            monorepo: s.monorepo,
            region: s.region,
            pue: s.pue,
            score: s.score,
            total_kwh: s.total_kwh,
            waste_kwh: s.waste_kwh,
            co2: s.co2,
            sci: s.sci,
            edr: s.edr,
            crit: s.crit,
            high: s.high,
            med: s.med,
            low: s.low,
        }
    }
}

const SEED_TEAMS: &[SeedTeamDef] = &[
    SeedTeamDef {
        name: "Green FinOps Squad",
        lead: "Liam O'Connor",
        space: "GREENFIN",
        bu: "Cloud FinOps & Sustainability",
        languages: &["Go", "Rust", "TypeScript"],
        repos: &[
            StaticSeedRepoDef {
                name: "acme/carbon-telemetry-ingest",
                lang: "Go",
                sec_lang: "SQL",
                monorepo: false,
                region: "europe-north1 (Finland)",
                pue: 1.09,
                score: 94.1,
                total_kwh: 940,
                waste_kwh: 22,
                co2: 48.2,
                sci: 0.52,
                edr: 1.2,
                crit: 0,
                high: 1,
                med: 2,
                low: 2,
            },
            StaticSeedRepoDef {
                name: "acme/graviton-rightsizing-engine",
                lang: "Rust",
                sec_lang: "Terraform",
                monorepo: false,
                region: "europe-north1 (Finland)",
                pue: 1.09,
                score: 92.4,
                total_kwh: 1120,
                waste_kwh: 28,
                co2: 61.5,
                sci: 0.61,
                edr: 1.5,
                crit: 0,
                high: 1,
                med: 3,
                low: 2,
            },
            StaticSeedRepoDef {
                name: "acme/spot-capacity-orchestrator",
                lang: "TypeScript",
                sec_lang: "Go",
                monorepo: true,
                region: "us-west1 (Oregon)",
                pue: 1.09,
                score: 90.2,
                total_kwh: 1280,
                waste_kwh: 34,
                co2: 71.0,
                sci: 0.74,
                edr: 1.9,
                crit: 0,
                high: 2,
                med: 4,
                low: 2,
            },
        ],
    },
    SeedTeamDef {
        name: "Checkout Velocity",
        lead: "Mateo Silva",
        space: "CHECKOUT",
        bu: "Payments & Settlement",
        languages: &["Rust", "Java", "TypeScript"],
        repos: &[
            StaticSeedRepoDef {
                name: "acme/payment-gateway",
                lang: "Rust",
                sec_lang: "SQL",
                monorepo: false,
                region: "europe-west2 (London)",
                pue: 1.09,
                score: 89.6,
                total_kwh: 2140,
                waste_kwh: 38,
                co2: 111.3,
                sci: 0.94,
                edr: 1.8,
                crit: 0,
                high: 3,
                med: 5,
                low: 4,
            },
            StaticSeedRepoDef {
                name: "acme/checkout-orchestrator",
                lang: "Java",
                sec_lang: "SQL",
                monorepo: false,
                region: "us-east4 (Northern Virginia)",
                pue: 1.09,
                score: 86.4,
                total_kwh: 2680,
                waste_kwh: 54,
                co2: 138.2,
                sci: 1.18,
                edr: 2.3,
                crit: 0,
                high: 3,
                med: 5,
                low: 4,
            },
            StaticSeedRepoDef {
                name: "acme/idempotency-ledger-svc",
                lang: "Rust",
                sec_lang: "Protobuf",
                monorepo: false,
                region: "northamerica-northeast1 (Montreal)",
                pue: 1.09,
                score: 88.9,
                total_kwh: 1520,
                waste_kwh: 32,
                co2: 79.4,
                sci: 0.88,
                edr: 1.7,
                crit: 0,
                high: 2,
                med: 4,
                low: 3,
            },
        ],
    },
    SeedTeamDef {
        name: "StreamForge Pipeline",
        lead: "Amina Hassan",
        space: "STREAM",
        bu: "Market Data & Streaming",
        languages: &["Python", "Rust", "Go"],
        repos: &[
            StaticSeedRepoDef {
                name: "acme/kafka-carbon-consumer",
                lang: "Rust",
                sec_lang: "SQL",
                monorepo: false,
                region: "europe-west2 (London)",
                pue: 1.09,
                score: 87.5,
                total_kwh: 1840,
                waste_kwh: 48,
                co2: 122.0,
                sci: 1.05,
                edr: 2.1,
                crit: 0,
                high: 2,
                med: 4,
                low: 3,
            },
            StaticSeedRepoDef {
                name: "acme/ml-batch-scorer",
                lang: "Python",
                sec_lang: "SQL",
                monorepo: false,
                region: "us-east4 (Northern Virginia)",
                pue: 1.09,
                score: 73.2,
                total_kwh: 3420,
                waste_kwh: 164,
                co2: 412.6,
                sci: 1.84,
                edr: 5.6,
                crit: 1,
                high: 5,
                med: 8,
                low: 6,
            },
        ],
    },
];

const EXTRA_TEAM_NAMES: &[(&str, &str, &str)] = &[
    (
        "Treasury Liquidity Mesh",
        "Elena Vance",
        "Global Markets & Treasury",
    ),
    (
        "Core Swift Clearing",
        "Tariq Al-Mansoor",
        "Institutional Payments",
    ),
    (
        "Retail Mobile Banking",
        "Priya Nair",
        "Wealth & Personal Banking",
    ),
    (
        "Risk & Basel Analytics",
        "Soren Lindqvist",
        "Enterprise Risk",
    ),
    (
        "Card Fraud Intelligence",
        "Nadia Okafor",
        "Fraud & Financial Crime",
    ),
    (
        "FX Algorithmic Execution",
        "Kenji Sato",
        "Markets & Securities",
    ),
    ("Open Banking APIs", "Chloe Martin", "Digital Channels"),
    (
        "Identity & Zero Trust",
        "Noah Patel",
        "Cybersecurity Platform",
    ),
    ("Cloud SQL Reliability", "Hannah Kim", "Core Infrastructure"),
    (
        "GKE Autopilot Platform",
        "David Park",
        "Platform Engineering",
    ),
    ("Mortgage Origination", "Sara Iyer", "Retail Lending"),
    (
        "Commercial Trade Finance",
        "Omar Farooq",
        "Commercial Banking",
    ),
    ("Wealth Portfolio Hub", "Mei Chen", "Private Banking"),
    ("Regulatory Reporting", "Ethan Brooks", "Compliance & Audit"),
    ("Ledger Reconciliation", "Zoe Silva", "Core Accounting"),
    ("Real-Time Sanctions", "Rajesh Rao", "Financial Crime"),
    ("Customer Onboarding KYC", "Nora Jensen", "Digital Identity"),
    ("SEPA Instant Rails", "Samir Bose", "European Payments"),
    ("ACH Settlement Engine", "Mina Cho", "US Core Banking"),
    ("NPP Fast Payments", "Leo Murphy", "ANZ Banking"),
    ("Data Mesh Governance", "Anika Novak", "Enterprise Data"),
    ("Observability Fabric", "Finn Tanaka", "SRE & Telemetry"),
    ("API Gateway Edge", "Hana Rossi", "Platform Networking"),
    (
        "Carbon FinOps Ledger",
        "Victor Dubois",
        "ESG & Sustainability",
    ),
    (
        "Mainframe Offload Bridge",
        "Clara Evans",
        "Core Modernization",
    ),
];

/// Seeds demo teams, repositories, and default login accounts if `organizations` is empty.
pub async fn seed_demo_data_if_empty(
    pools: &DatabasePools,
    auth: &PasswordAndJwtManager,
) -> Result<()> {
    let org_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM organizations")
        .fetch_one(&pools.primary)
        .await?;

    if org_count > 0 {
        return Ok(());
    }

    info!(
        "Seeding EcoScan enterprise demo dataset (28 agile teams, 60 repositories, Pact fixtures)"
    );
    let mut tx = pools.primary.begin().await?;

    let org_id: i64 = sqlx::query_scalar(
        "INSERT INTO organizations (slug, name, industry, default_gcp_region, tier)
         VALUES ('acme', 'Acme Global Financial Group', 'Banking & Financial Services', 'europe-west2', 'enterprise')
         RETURNING id",
    )
    .fetch_one(&mut *tx)
    .await?;

    // Seed Pact & admin users with real Argon2id hashes
    let demo_hash = auth.hash_password("EcoScanSecure2026")?;
    let admin_hash = auth.hash_password("EcoScanAdmin2026!")?;

    sqlx::query(
        "INSERT INTO users (org_id, email, full_name, initials, role, rbac_role, password_hash)
         VALUES
            ($1, 'john.doe@acme.io', 'John Doe', 'JD', 'VP Engineering', 'org_admin', $2),
            ($1, 'admin@ecoscan.internal', 'Platform Admin', 'PA', 'Platform Admin', 'platform_admin', $3)
         ON CONFLICT (email_lower) DO NOTHING",
    )
    .bind(org_id)
    .bind(&demo_hash)
    .bind(&admin_hash)
    .execute(&mut *tx)
    .await?;

    // Build all 28 teams (first 3 rich explicit + 25 realistic banking agile squads)
    let langs_cycle = ["Go", "Rust", "Java", "TypeScript", "Python"];
    let regions_cycle = [
        "europe-west2 (London)",
        "us-east4 (Northern Virginia)",
        "europe-north1 (Finland)",
        "australia-southeast1 (Sydney)",
        "northamerica-northeast1 (Montreal)",
    ];

    for (idx, t_def) in SEED_TEAMS.iter().enumerate() {
        let owned_repos: Vec<SeedRepoDef> = t_def.repos.iter().map(SeedRepoDef::from).collect();
        insert_seeded_team(
            &mut tx,
            org_id,
            idx + 1,
            t_def.name,
            t_def.lead,
            t_def.space,
            t_def.bu,
            t_def.languages,
            &owned_repos,
        )
        .await?;
    }

    for (offset, &(name, lead, bu)) in EXTRA_TEAM_NAMES.iter().enumerate() {
        let team_num = SEED_TEAMS.len() + offset + 1;
        let lang_a = langs_cycle[offset % langs_cycle.len()];
        let lang_b = langs_cycle[(offset + 1) % langs_cycle.len()];
        let region_a = regions_cycle[offset % regions_cycle.len()];
        let region_b = regions_cycle[(offset + 2) % regions_cycle.len()];

        let failing_cohort = offset % 5 == 4;
        let base_score = if failing_cohort {
            71.4 + ((offset % 4) as f64) * 1.5
        } else {
            82.5 + ((offset % 7) as f64) * 1.8
        };
        let crit = i32::from(failing_cohort);
        let sci_a = if failing_cohort {
            1.72
        } else {
            0.84 + ((offset % 4) as f64) * 0.12
        };
        let edr_a = if failing_cohort { 5.4 } else { 1.9 };
        let slug_prefix = name
            .to_ascii_lowercase()
            .replace(' ', "-")
            .replace('&', "and");

        let r1 = SeedRepoDef {
            name: format!("acme/{slug_prefix}-svc"),
            lang: lang_a,
            sec_lang: "SQL",
            monorepo: offset % 4 == 0,
            region: region_a,
            pue: 1.09,
            score: round1(base_score),
            total_kwh: 1450 + ((offset as i32) * 85),
            waste_kwh: if failing_cohort {
                142
            } else {
                38 + ((offset as i32) % 25)
            },
            co2: round1(110.0 + (offset as f64) * 14.5),
            sci: sci_a,
            edr: edr_a,
            crit,
            high: 2 + ((offset as i32) % 3),
            med: 4 + ((offset as i32) % 4),
            low: 3,
        };
        let r2 = SeedRepoDef {
            name: format!("acme/{slug_prefix}-worker"),
            lang: lang_b,
            sec_lang: "Terraform",
            monorepo: false,
            region: region_b,
            pue: 1.09,
            score: round1((base_score + 2.1).min(96.8)),
            total_kwh: 1120 + ((offset as i32) * 60),
            waste_kwh: if failing_cohort {
                98
            } else {
                29 + ((offset as i32) % 18)
            },
            co2: round1(84.0 + (offset as f64) * 11.2),
            sci: (sci_a * 0.88).max(0.45),
            edr: if failing_cohort { 3.8 } else { 1.6 },
            crit: 0,
            high: 1 + ((offset as i32) % 2),
            med: 3,
            low: 2,
        };

        let space = format!("TEAM{team_num:02}");
        let langs = [lang_a, lang_b];
        insert_seeded_team(
            &mut tx,
            org_id,
            team_num,
            name,
            lead,
            &space,
            bu,
            &langs,
            &[r1, r2],
        )
        .await?;
    }

    PostgresTelemetryRepo::refresh_org_overview_tx(&mut tx, org_id).await?;
    tx.commit().await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn insert_seeded_team(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    org_id: i64,
    team_num: usize,
    name: &str,
    lead: &str,
    space: &str,
    bu: &str,
    languages: &[&str],
    repos: &[SeedRepoDef],
) -> Result<()> {
    let slug = sanitize_slug(name);
    let confluence = format!(
        "https://acme.atlassian.net/wiki/spaces/{space}/pages/{}",
        104000 + team_num * 317
    );

    let team_id: i64 = sqlx::query_scalar(
        "INSERT INTO teams (org_id, slug, name, lead_name, business_unit, confluence_url, languages_json)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         RETURNING id",
    )
    .bind(org_id)
    .bind(&slug)
    .bind(name)
    .bind(lead)
    .bind(bu)
    .bind(&confluence)
    .bind(serde_json::to_value(languages).unwrap_or(Value::Array(vec![])))
    .fetch_one(&mut **tx)
    .await?;

    let member_email = format!(
        "{}@acme.io",
        lead.to_ascii_lowercase().replace([' ', '\''], ".")
    );
    let members = vec![
        TeamMember {
            id: format!("m-{team_num}-0"),
            name: lead.to_string(),
            email: member_email,
            role: "Staff Engineer".to_string(),
        },
        TeamMember {
            id: format!("m-{team_num}-1"),
            name: format!("Alex Rivera ({space})"),
            email: format!("alex.{team_num}@acme.io"),
            role: "Platform SRE".to_string(),
        },
    ];

    for m in &members {
        sqlx::query(
            "INSERT INTO team_members (org_id, team_id, member_key, name, email, role)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(org_id)
        .bind(team_id)
        .bind(&m.id)
        .bind(&m.name)
        .bind(&m.email)
        .bind(&m.role)
        .execute(&mut **tx)
        .await?;
    }

    for r in repos {
        let total_issues = r.crit + r.high + r.med + r.low;
        let policy = evaluate_quality_gate(r.score, r.sci, i64::from(r.crit), r.edr);
        let gate = derive_gate_status(&policy);
        let grade = compute_eco_grade(r.score);
        let waste_cost = calculate_waste_cost_usd(i64::from(r.waste_kwh)) as i32;
        let impact = calculate_real_world_impact(
            ((f64::from(r.total_kwh)) * 0.16).round() as i64,
            r.co2 * 2.1,
            f64::from(r.total_kwh) * 1.9,
            &format!("GCP PUE {:.2} + Axion ARM64", r.pue),
        );
        let trends = build_synthetic_trends(r.score, f64::from(r.waste_kwh), r.co2, r.sci);
        let comparison = ScanComparison {
            cache_hit_pct: if gate.as_str() == "PASSED" {
                94.0
            } else {
                86.0
            },
            total_issues: i64::from(total_issues),
            issues_delta: if gate.as_str() == "PASSED" { -3 } else { 2 },
            resolved_issues: if gate.as_str() == "PASSED" { 4 } else { 1 },
            newly_added: if gate.as_str() == "PASSED" { 1 } else { 3 },
            files_changed: 14,
            files_reanalyzed: 6,
            energy_impact_kwh: if gate.as_str() == "PASSED" {
                -120.0
            } else {
                48.0
            },
            co2_impact_kg: if gate.as_str() == "PASSED" {
                -18.4
            } else {
                9.2
            },
            prev_score: round1(r.score - if gate.as_str() == "PASSED" { 3.2 } else { -1.4 }),
            curr_score: r.score,
            sqale_edr_pct: r.edr,
            sqale_grade: EcoGrade::A,
        };

        let sample_files = vec![
            OffendingFile {
                file_path: format!("src/service/batch_{}.{}", team_num, ext_for(r.lang)),
                issues: i64::from((r.high + r.med).max(1)),
                energy_waste_kwh: round1(f64::from(r.waste_kwh) * 0.55),
                co2_impact_kg: round1(r.co2 * 0.35),
                top_severity: if r.crit > 0 {
                    SeverityLevel::Critical
                } else {
                    SeverityLevel::High
                },
            },
            OffendingFile {
                file_path: "sql/ledger_queries.sql".to_string(),
                issues: i64::from(r.med.max(1)),
                energy_waste_kwh: round1(f64::from(r.waste_kwh) * 0.3),
                co2_impact_kg: round1(r.co2 * 0.2),
                top_severity: SeverityLevel::Medium,
            },
        ];

        let sample_rules = vec![
            OffendingRule {
                rule_id: "CALLGRAPH-N1".to_string(),
                rule_name: "N+1 Query Inside Request Loop".to_string(),
                count: i64::from(r.high.max(1)),
                energy_impact_kwh: 14.2,
                severity: SeverityLevel::High,
            },
            OffendingRule {
                rule_id: "CAST-06".to_string(),
                rule_name: "Unbounded SELECT * Projection".to_string(),
                count: i64::from(r.med.max(1)),
                energy_impact_kwh: 11.8,
                severity: SeverityLevel::Medium,
            },
        ];

        let mut sample_findings = vec![
            SustainabilityFinding {
                id: format!("f-{}-1", r.name),
                severity: if r.crit > 0 {
                    SeverityLevel::Critical
                } else {
                    SeverityLevel::High
                },
                rule_id: if r.crit > 0 {
                    "GSF-02".into()
                } else {
                    "CALLGRAPH-N1".into()
                },
                rule_name: if r.crit > 0 {
                    "Carbon-Blind Batch Scheduling Window".into()
                } else {
                    "N+1 Query Inside Request Loop".into()
                },
                location: format!("src/service/batch_{}.{}:42:9", team_num, ext_for(r.lang)),
                suggested_fix: "Hoist DB lookup outside loop using batched UNNEST / ANY($1) query"
                    .into(),
            },
            SustainabilityFinding {
                id: format!("f-{}-2", r.name),
                severity: SeverityLevel::Medium,
                rule_id: "CAST-06".into(),
                rule_name: "Unbounded SELECT * Projection".into(),
                location: "sql/ledger_queries.sql:18:1".into(),
                suggested_fix: "Specify explicit projection columns and indexed WHERE predicate"
                    .into(),
            },
        ];
        if r.low > 0 {
            sample_findings.push(SustainabilityFinding {
                id: format!("f-{}-3", r.name),
                severity: SeverityLevel::Low,
                rule_id: "GCI89".into(),
                rule_name: "Unguarded Debug Log String Formatting".into(),
                location: format!("src/telemetry/exporter.{}:88:5", ext_for(r.lang)),
                suggested_fix: "Guard debug formatting behind tracing::enabled! level check".into(),
            });
        }

        sqlx::query(
            "INSERT INTO repositories (
                org_id, team_id, public_id, name, url, language, secondary_language,
                repo_type, default_branch, cloud_provider, cloud_region, pue,
                score, grade, gate, total_energy_kwh, avoidable_waste_kwh, waste_cost_usd,
                co2_kg_yr, sci_g_per_1k_req, sqale_edr_pct, open_issues,
                critical_count, high_count, medium_count, low_count,
                trends_json, real_world_impact_json, quality_gate_policy_json,
                scan_comparison_json, top_offending_files_json, top_offending_rules_json,
                latest_findings_json
             ) VALUES (
                $1, $2, $3, $4, $5, $6, $7,
                $8, 'main', 'gcp', $9, $10,
                $11, $12, $13, $14, $15, $16,
                $17, $18, $19, $20,
                $21, $22, $23, $24,
                $25, $26, $27,
                $28, $29, $30,
                $31
             )",
        )
        .bind(org_id)
        .bind(team_id)
        .bind(&r.name)
        .bind(&r.name)
        .bind(format!("https://github.com/{}", r.name))
        .bind(r.lang)
        .bind(r.sec_lang)
        .bind(if r.monorepo {
            "Monorepo"
        } else {
            "Single Repo"
        })
        .bind(r.region)
        .bind(r.pue)
        .bind(r.score)
        .bind(grade.as_str())
        .bind(gate.as_str())
        .bind(r.total_kwh)
        .bind(r.waste_kwh)
        .bind(waste_cost)
        .bind(r.co2)
        .bind(r.sci)
        .bind(r.edr)
        .bind(total_issues)
        .bind(r.crit)
        .bind(r.high)
        .bind(r.med)
        .bind(r.low)
        .bind(serde_json::to_value(&trends).unwrap_or(Value::Null))
        .bind(serde_json::to_value(&impact).unwrap_or(Value::Null))
        .bind(serde_json::to_value(&policy).unwrap_or(Value::Null))
        .bind(serde_json::to_value(&comparison).unwrap_or(Value::Null))
        .bind(serde_json::to_value(&sample_files).unwrap_or(Value::Null))
        .bind(serde_json::to_value(&sample_rules).unwrap_or(Value::Null))
        .bind(serde_json::to_value(&sample_findings).unwrap_or(Value::Null))
        .execute(&mut **tx)
        .await?;
    }

    PostgresTelemetryRepo::refresh_team_rollups_tx(tx, team_id).await?;
    Ok(())
}

fn ext_for(lang: &str) -> &'static str {
    match lang {
        "Rust" => "rs",
        "Go" => "go",
        "Python" => "py",
        "Java" => "java",
        _ => "ts",
    }
}
