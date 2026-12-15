//! Energy, Software Carbon Intensity (SCI / ISO 21031), server idle-vs-active power modeling,
//! and pre/post-optimization CO2 savings estimates grounded in open-source methodologies:
//! - Green Software Foundation SCI (ISO/IEC 21031:2024) & Impact Framework (Teads curve / TDP)
//! - Cloud Carbon Footprint (CCF minWatts/maxWatts, 0.392 W/GB RAM, regional EPA/EEA intensity)
//! - Uptime Institute average facility PUE (1.52) vs hyperscaler fleet PUE (AWS 1.14, GCP 1.09)
//! - Barroso & Hölzle Energy-Proportional Computing idle power floors & DVFS CMOS scaling (C * V^2 * f)
//! - Boavizta embodied hardware carbon amortization
//! - Green Web Foundation CO2.js Sustainable Web Design Model v4 (0.300 kWh/GB, 494 gCO2eq/kWh)
//! - Pereira et al. (SLE 2017) Energy Efficiency across Programming Languages

use crate::model::{IssueCategory, Language, ScanReport, Severity};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// CCF standardized memory power draw per gigabyte (DDR4/DDR5 average).
pub const CCF_RAM_WATTS_PER_GB: f64 = 0.392;
/// SWDM v4 operational energy intensity per GB transferred (DC 0.055 + Net 0.059 + Device 0.080).
pub const SWDM4_OP_KWH_PER_GB: f64 = 0.194;
/// SWDM v4 embodied energy intensity per GB transferred (DC 0.012 + Net 0.013 + Device 0.081).
pub const SWDM4_EMBODIED_KWH_PER_GB: f64 = 0.106;
/// SWDM v4 blended total energy intensity per GB transferred.
pub const SWDM4_TOTAL_KWH_PER_GB: f64 = 0.300;
/// Hours in a standard non-leap year.
pub const HOURS_PER_YEAR: f64 = 8_760.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeploymentProfile {
    #[serde(default)]
    pub grid_source: Option<String>,
    pub profile_name: String,
    pub environment_kind: String,
    pub grid_region: String,
    /// Grid carbon intensity (I) in gCO2eq/kWh.
    pub carbon_intensity_g_kwh: f64,
    /// Data center Power Usage Effectiveness (PUE = Total Facility / IT Equipment Energy).
    pub pue: f64,
    /// Server / slice baseline power draw at 0% idle CPU utilization (Watts).
    pub min_watts: f64,
    /// Server / slice peak power draw at 100% CPU utilization and nominal frequency (Watts).
    pub max_watts: f64,
    /// Allocated RAM (GB) for this workload or server.
    pub ram_gb: f64,
    /// Average active CPU utilization percentage (0.0..=100.0).
    pub cpu_util_pct: f64,
    /// CPU frequency scaling ratio vs nominal boost/base (e.g. 1.0 = nominal, 0.75 = DVFS eco-capped).
    pub freq_ratio: f64,
    /// Total hardware manufacturing embodied emissions TE (kgCO2eq) for the host hardware.
    pub embodied_kg_total: f64,
    /// Expected hardware lifespan EL in years (default 4.0 years per CCF / Uptime conventions).
    pub lifespan_years: f64,
    /// Share of physical server allocated to this workload (1.0 = dedicated host, 0.0625 = 2/32 vCPU VM).
    pub resource_share: f64,
    /// Estimated fraction of request time spent I/O bound (0.0 = pure CPU math, 0.75 = typical DB/API service).
    pub io_bound_fraction: f64,
    /// Monthly functional units / requests R (used for SCI = ((E * I) + M) / R).
    pub monthly_requests: f64,
    /// Monthly data egress / web payload transfer in GB (used for SWDM v4).
    pub monthly_payload_gb: f64,
    /// Optional cloud instance SKU applied via `--instance` (e.g. `m6i.xlarge`, `m7g.xlarge`).
    #[serde(default)]
    pub instance_type: Option<String>,
}

/// Hardware & embodied carbon specification for a cloud VM SKU (CCF / Boavizta grounded).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudInstanceSpec {
    pub instance_type: String,
    pub provider: String,
    pub arch: String,
    pub vcpus: u32,
    pub min_watts: f64,
    pub max_watts: f64,
    pub ram_gb: f64,
    pub resource_share: f64,
    pub embodied_kg_total: f64,
    pub arm_alternative: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstanceMigrationAdvice {
    pub current_instance: String,
    pub current_arch: String,
    pub recommended_instance: String,
    pub recommended_arch: String,
    pub current_co2_kg_year: f64,
    pub recommended_co2_kg_year: f64,
    pub co2_saved_kg_year: f64,
    pub reduction_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionCarbonAlternative {
    pub profile_name: String,
    pub region_label: String,
    pub carbon_intensity_g_kwh: f64,
    pub pue: f64,
    pub annual_total_co2_kg: f64,
    pub delta_pct_vs_current: f64,
}

pub fn lookup_instance_spec(raw: &str) -> Option<CloudInstanceSpec> {
    let key = raw.trim();
    match key.to_ascii_lowercase().as_str() {
        "t3.micro" => Some(CloudInstanceSpec {
            instance_type: "t3.micro".into(),
            provider: "AWS".into(),
            arch: "x86_64".into(),
            vcpus: 2,
            min_watts: 1.4,
            max_watts: 6.0,
            ram_gb: 1.0,
            resource_share: 0.03125,
            embodied_kg_total: 1000.0,
            arm_alternative: Some("t4g.micro".into()),
        }),
        "t3.medium" => Some(CloudInstanceSpec {
            instance_type: "t3.medium".into(),
            provider: "AWS".into(),
            arch: "x86_64".into(),
            vcpus: 2,
            min_watts: 2.2,
            max_watts: 9.5,
            ram_gb: 4.0,
            resource_share: 0.0625,
            embodied_kg_total: 1000.0,
            arm_alternative: Some("t4g.medium".into()),
        }),
        "t4g.micro" => Some(CloudInstanceSpec {
            instance_type: "t4g.micro".into(),
            provider: "AWS".into(),
            arch: "ARM64 Graviton2".into(),
            vcpus: 2,
            min_watts: 0.9,
            max_watts: 3.6,
            ram_gb: 1.0,
            resource_share: 0.03125,
            embodied_kg_total: 900.0,
            arm_alternative: None,
        }),
        "t4g.medium" => Some(CloudInstanceSpec {
            instance_type: "t4g.medium".into(),
            provider: "AWS".into(),
            arch: "ARM64 Graviton2".into(),
            vcpus: 2,
            min_watts: 1.4,
            max_watts: 5.8,
            ram_gb: 4.0,
            resource_share: 0.0625,
            embodied_kg_total: 900.0,
            arm_alternative: None,
        }),
        "m5.large" => Some(CloudInstanceSpec {
            instance_type: "m5.large".into(),
            provider: "AWS".into(),
            arch: "x86_64 Intel Skylake".into(),
            vcpus: 2,
            min_watts: 3.8,
            max_watts: 14.5,
            ram_gb: 8.0,
            resource_share: 0.0417,
            embodied_kg_total: 1100.0,
            arm_alternative: Some("m7g.large".into()),
        }),
        "m5.xlarge" => Some(CloudInstanceSpec {
            instance_type: "m5.xlarge".into(),
            provider: "AWS".into(),
            arch: "x86_64 Intel Skylake".into(),
            vcpus: 4,
            min_watts: 7.5,
            max_watts: 29.0,
            ram_gb: 16.0,
            resource_share: 0.0833,
            embodied_kg_total: 1100.0,
            arm_alternative: Some("m7g.xlarge".into()),
        }),
        "m6i.large" => Some(CloudInstanceSpec {
            instance_type: "m6i.large".into(),
            provider: "AWS".into(),
            arch: "x86_64 Intel Ice Lake".into(),
            vcpus: 2,
            min_watts: 3.5,
            max_watts: 13.8,
            ram_gb: 8.0,
            resource_share: 0.03125,
            embodied_kg_total: 1150.0,
            arm_alternative: Some("m7g.large".into()),
        }),
        "m6i.xlarge" => Some(CloudInstanceSpec {
            instance_type: "m6i.xlarge".into(),
            provider: "AWS".into(),
            arch: "x86_64 Intel Ice Lake".into(),
            vcpus: 4,
            min_watts: 7.0,
            max_watts: 27.6,
            ram_gb: 16.0,
            resource_share: 0.0625,
            embodied_kg_total: 1150.0,
            arm_alternative: Some("m7g.xlarge".into()),
        }),
        "m6i.2xlarge" => Some(CloudInstanceSpec {
            instance_type: "m6i.2xlarge".into(),
            provider: "AWS".into(),
            arch: "x86_64 Intel Ice Lake".into(),
            vcpus: 8,
            min_watts: 14.0,
            max_watts: 55.2,
            ram_gb: 32.0,
            resource_share: 0.125,
            embodied_kg_total: 1150.0,
            arm_alternative: Some("m7g.2xlarge".into()),
        }),
        "m7g.large" => Some(CloudInstanceSpec {
            instance_type: "m7g.large".into(),
            provider: "AWS".into(),
            arch: "ARM64 Graviton3".into(),
            vcpus: 2,
            min_watts: 2.1,
            max_watts: 8.2,
            ram_gb: 8.0,
            resource_share: 0.03125,
            embodied_kg_total: 920.0,
            arm_alternative: None,
        }),
        "m7g.xlarge" => Some(CloudInstanceSpec {
            instance_type: "m7g.xlarge".into(),
            provider: "AWS".into(),
            arch: "ARM64 Graviton3".into(),
            vcpus: 4,
            min_watts: 4.2,
            max_watts: 16.4,
            ram_gb: 16.0,
            resource_share: 0.0625,
            embodied_kg_total: 920.0,
            arm_alternative: None,
        }),
        "m7g.2xlarge" => Some(CloudInstanceSpec {
            instance_type: "m7g.2xlarge".into(),
            provider: "AWS".into(),
            arch: "ARM64 Graviton3".into(),
            vcpus: 8,
            min_watts: 8.4,
            max_watts: 32.8,
            ram_gb: 32.0,
            resource_share: 0.125,
            embodied_kg_total: 920.0,
            arm_alternative: None,
        }),
        "c6i.large" => Some(CloudInstanceSpec {
            instance_type: "c6i.large".into(),
            provider: "AWS".into(),
            arch: "x86_64 Intel Ice Lake".into(),
            vcpus: 2,
            min_watts: 3.4,
            max_watts: 13.2,
            ram_gb: 4.0,
            resource_share: 0.03125,
            embodied_kg_total: 1100.0,
            arm_alternative: Some("c7g.large".into()),
        }),
        "c6i.xlarge" => Some(CloudInstanceSpec {
            instance_type: "c6i.xlarge".into(),
            provider: "AWS".into(),
            arch: "x86_64 Intel Ice Lake".into(),
            vcpus: 4,
            min_watts: 6.8,
            max_watts: 26.4,
            ram_gb: 8.0,
            resource_share: 0.0625,
            embodied_kg_total: 1100.0,
            arm_alternative: Some("c7g.xlarge".into()),
        }),
        "c7g.large" => Some(CloudInstanceSpec {
            instance_type: "c7g.large".into(),
            provider: "AWS".into(),
            arch: "ARM64 Graviton3".into(),
            vcpus: 2,
            min_watts: 1.9,
            max_watts: 7.4,
            ram_gb: 4.0,
            resource_share: 0.03125,
            embodied_kg_total: 900.0,
            arm_alternative: None,
        }),
        "c7g.xlarge" => Some(CloudInstanceSpec {
            instance_type: "c7g.xlarge".into(),
            provider: "AWS".into(),
            arch: "ARM64 Graviton3".into(),
            vcpus: 4,
            min_watts: 3.8,
            max_watts: 14.8,
            ram_gb: 8.0,
            resource_share: 0.0625,
            embodied_kg_total: 900.0,
            arm_alternative: None,
        }),
        "n2-standard-4" => Some(CloudInstanceSpec {
            instance_type: "n2-standard-4".into(),
            provider: "GCP".into(),
            arch: "x86_64 Intel Cascade/Ice".into(),
            vcpus: 4,
            min_watts: 6.9,
            max_watts: 27.0,
            ram_gb: 16.0,
            resource_share: 0.0625,
            embodied_kg_total: 1120.0,
            arm_alternative: Some("t2a-standard-4".into()),
        }),
        "t2a-standard-4" => Some(CloudInstanceSpec {
            instance_type: "t2a-standard-4".into(),
            provider: "GCP".into(),
            arch: "ARM64 Ampere Altra".into(),
            vcpus: 4,
            min_watts: 4.0,
            max_watts: 15.8,
            ram_gb: 16.0,
            resource_share: 0.0625,
            embodied_kg_total: 910.0,
            arm_alternative: None,
        }),
        "standard_d4s_v5" => Some(CloudInstanceSpec {
            instance_type: "Standard_D4s_v5".into(),
            provider: "Azure".into(),
            arch: "x86_64 Intel Ice Lake".into(),
            vcpus: 4,
            min_watts: 7.0,
            max_watts: 27.5,
            ram_gb: 16.0,
            resource_share: 0.0625,
            embodied_kg_total: 1150.0,
            arm_alternative: Some("m7g.xlarge".into()),
        }),
        "g5.xlarge" => Some(CloudInstanceSpec {
            instance_type: "g5.xlarge".into(),
            provider: "AWS GPU (A10G)".into(),
            arch: "x86_64 + 1x NVIDIA A10G".into(),
            vcpus: 4,
            min_watts: 45.0,
            max_watts: 185.0,
            ram_gb: 16.0,
            resource_share: 0.125,
            embodied_kg_total: 1800.0,
            arm_alternative: None,
        }),
        _ => None,
    }
}

pub fn available_instance_names() -> &'static [&'static str] {
    &[
        "t3.micro",
        "t3.medium",
        "t4g.micro",
        "t4g.medium",
        "m5.large",
        "m5.xlarge",
        "m6i.large",
        "m6i.xlarge",
        "m6i.2xlarge",
        "m7g.large",
        "m7g.xlarge",
        "m7g.2xlarge",
        "c6i.large",
        "c6i.xlarge",
        "c7g.large",
        "c7g.xlarge",
        "n2-standard-4",
        "t2a-standard-4",
        "Standard_D4s_v5",
        "g5.xlarge",
    ]
}

/// Parses an Electricity Maps JSON snapshot (`{"carbonIntensity": 52, ...}` or `{"data":{"carbonIntensity":...}}`).
pub fn parse_electricity_maps_json(raw: &str) -> Option<(f64, Option<String>)> {
    let val: serde_json::Value = serde_json::from_str(raw).ok()?;
    let intensity = val
        .get("carbonIntensity")
        .and_then(|v| v.as_f64())
        .or_else(|| {
            val.get("data")
                .and_then(|d| d.get("carbonIntensity"))
                .and_then(|v| v.as_f64())
        })?;
    let zone = val
        .get("zone")
        .and_then(|v| v.as_str())
        .or_else(|| {
            val.get("data")
                .and_then(|d| d.get("zone"))
                .and_then(|v| v.as_str())
        })
        .map(ToString::to_string);
    Some((intensity, zone))
}

impl Default for DeploymentProfile {
    fn default() -> Self {
        Self::from_preset("onprem")
    }
}

impl DeploymentProfile {
    /// Returns a grounded preset matching published CCF, Uptime Institute, EEA/EPA, and SWDM v4 factors.
    pub fn from_preset(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "aws-us-east-1" | "us-east-1" | "aws" | "aws-us" => Self {
                grid_source: None,
                profile_name: "aws-us-east-1".to_string(),
                environment_kind: "Cloud VM/Containers (AWS US East)".to_string(),
                grid_region: "US-SERC (EPA eGRID)".to_string(),
                carbon_intensity_g_kwh: 415.76,
                pue: 1.14,
                min_watts: 3.5,
                max_watts: 14.0,
                ram_gb: 8.0,
                cpu_util_pct: 30.0,
                freq_ratio: 1.0,
                embodied_kg_total: 1000.0,
                lifespan_years: 4.0,
                resource_share: 0.0625,
                io_bound_fraction: 0.60,
                monthly_requests: 1_000_000.0,
                monthly_payload_gb: 50.0,
                instance_type: None,
            },
            "aws-eu-west-3" | "eu-west-3" | "france" => Self {
                grid_source: None,
                profile_name: "aws-eu-west-3".to_string(),
                environment_kind: "Cloud VM/Containers (AWS Paris)".to_string(),
                grid_region: "France (EEA)".to_string(),
                carbon_intensity_g_kwh: 52.0,
                pue: 1.14,
                min_watts: 3.5,
                max_watts: 14.0,
                ram_gb: 8.0,
                cpu_util_pct: 30.0,
                freq_ratio: 1.0,
                embodied_kg_total: 1000.0,
                lifespan_years: 4.0,
                resource_share: 0.0625,
                io_bound_fraction: 0.60,
                monthly_requests: 1_000_000.0,
                monthly_payload_gb: 50.0,
                instance_type: None,
            },
            "aws-eu-north-1" | "eu-north-1" | "sweden" => Self {
                grid_source: None,
                profile_name: "aws-eu-north-1".to_string(),
                environment_kind: "Cloud VM/Containers (AWS Stockholm)".to_string(),
                grid_region: "Sweden (EEA)".to_string(),
                carbon_intensity_g_kwh: 8.0,
                pue: 1.14,
                min_watts: 3.5,
                max_watts: 14.0,
                ram_gb: 8.0,
                cpu_util_pct: 30.0,
                freq_ratio: 1.0,
                embodied_kg_total: 1000.0,
                lifespan_years: 4.0,
                resource_share: 0.0625,
                io_bound_fraction: 0.60,
                monthly_requests: 1_000_000.0,
                monthly_payload_gb: 50.0,
                instance_type: None,
            },
            "aws-ap-south-1" | "ap-south-1" | "india" => Self {
                grid_source: None,
                profile_name: "aws-ap-south-1".to_string(),
                environment_kind: "Cloud VM/Containers (AWS Mumbai)".to_string(),
                grid_region: "India (CCF)".to_string(),
                carbon_intensity_g_kwh: 708.0,
                pue: 1.14,
                min_watts: 3.5,
                max_watts: 14.0,
                ram_gb: 8.0,
                cpu_util_pct: 30.0,
                freq_ratio: 1.0,
                embodied_kg_total: 1000.0,
                lifespan_years: 4.0,
                resource_share: 0.0625,
                io_bound_fraction: 0.60,
                monthly_requests: 1_000_000.0,
                monthly_payload_gb: 50.0,
                instance_type: None,
            },
            "gcp" | "gcp-europe-north1" | "gcp-finland" | "gcp-eu" => Self {
                grid_source: None,
                profile_name: "gcp-europe-north1".to_string(),
                environment_kind: "Cloud VM/Containers (GCP Finland)".to_string(),
                grid_region: "Finland / Google 12m PUE".to_string(),
                carbon_intensity_g_kwh: 26.0,
                pue: 1.09,
                min_watts: 3.5,
                max_watts: 14.0,
                ram_gb: 8.0,
                cpu_util_pct: 30.0,
                freq_ratio: 1.0,
                embodied_kg_total: 1000.0,
                lifespan_years: 4.0,
                resource_share: 0.0625,
                io_bound_fraction: 0.60,
                monthly_requests: 1_000_000.0,
                monthly_payload_gb: 50.0,
                instance_type: None,
            },
            "gcp-europe-west2" | "gcp-london" | "gcp-uk" => Self {
                grid_source: None,
                profile_name: "gcp-europe-west2".to_string(),
                environment_kind: "Cloud VM/Containers (GCP London)".to_string(),
                grid_region: "UK National Grid / Google PUE 1.09".to_string(),
                carbon_intensity_g_kwh: 162.0,
                pue: 1.09,
                min_watts: 3.5,
                max_watts: 14.0,
                ram_gb: 8.0,
                cpu_util_pct: 30.0,
                freq_ratio: 1.0,
                embodied_kg_total: 1000.0,
                lifespan_years: 4.0,
                resource_share: 0.0625,
                io_bound_fraction: 0.60,
                monthly_requests: 1_000_000.0,
                monthly_payload_gb: 50.0,
                instance_type: None,
            },
            "gcp-us-east4" | "gcp-virginia" => Self {
                grid_source: None,
                profile_name: "gcp-us-east4".to_string(),
                environment_kind: "Cloud VM/Containers (GCP Northern Virginia)".to_string(),
                grid_region: "US-RFC / Google PUE 1.09".to_string(),
                carbon_intensity_g_kwh: 338.0,
                pue: 1.09,
                min_watts: 3.5,
                max_watts: 14.0,
                ram_gb: 8.0,
                cpu_util_pct: 30.0,
                freq_ratio: 1.0,
                embodied_kg_total: 1000.0,
                lifespan_years: 4.0,
                resource_share: 0.0625,
                io_bound_fraction: 0.60,
                monthly_requests: 1_000_000.0,
                monthly_payload_gb: 50.0,
                instance_type: None,
            },
            "gcp-australia-southeast1" | "gcp-sydney" => Self {
                grid_source: None,
                profile_name: "gcp-australia-southeast1".to_string(),
                environment_kind: "Cloud VM/Containers (GCP Sydney)".to_string(),
                grid_region: "Australia NSW / Google PUE 1.09".to_string(),
                carbon_intensity_g_kwh: 540.0,
                pue: 1.09,
                min_watts: 3.5,
                max_watts: 14.0,
                ram_gb: 8.0,
                cpu_util_pct: 30.0,
                freq_ratio: 1.0,
                embodied_kg_total: 1000.0,
                lifespan_years: 4.0,
                resource_share: 0.0625,
                io_bound_fraction: 0.60,
                monthly_requests: 1_000_000.0,
                monthly_payload_gb: 50.0,
                instance_type: None,
            },
            "gcp-northamerica-northeast1" | "gcp-montreal" => Self {
                grid_source: None,
                profile_name: "gcp-northamerica-northeast1".to_string(),
                environment_kind: "Cloud VM/Containers (GCP Montreal)".to_string(),
                grid_region: "Quebec Hydro / Google PUE 1.09".to_string(),
                carbon_intensity_g_kwh: 12.0,
                pue: 1.09,
                min_watts: 3.5,
                max_watts: 14.0,
                ram_gb: 8.0,
                cpu_util_pct: 30.0,
                freq_ratio: 1.0,
                embodied_kg_total: 1000.0,
                lifespan_years: 4.0,
                resource_share: 0.0625,
                io_bound_fraction: 0.60,
                monthly_requests: 1_000_000.0,
                monthly_payload_gb: 50.0,
                instance_type: None,
            },
            "azure" | "azure-eastus" | "azure-uk" | "azure-east" => Self {
                grid_source: None,
                profile_name: "azure-eastus".to_string(),
                environment_kind: "Cloud VM/Containers (Azure East US)".to_string(),
                grid_region: "US East (EPA eGRID)".to_string(),
                carbon_intensity_g_kwh: 415.76,
                pue: 1.18,
                min_watts: 3.5,
                max_watts: 14.0,
                ram_gb: 8.0,
                cpu_util_pct: 30.0,
                freq_ratio: 1.0,
                embodied_kg_total: 1000.0,
                lifespan_years: 4.0,
                resource_share: 0.0625,
                io_bound_fraction: 0.60,
                monthly_requests: 1_000_000.0,
                monthly_payload_gb: 50.0,
                instance_type: None,
            },
            _ => Self {
                grid_source: None,
                profile_name: "onprem".to_string(),
                environment_kind: "Company On-Premises Server (1U/2U Host)".to_string(),
                grid_region: "Global Average (Ember / SWDM v4)".to_string(),
                carbon_intensity_g_kwh: 494.0,
                pue: 1.52,
                min_watts: 95.0,
                max_watts: 220.0,
                ram_gb: 32.0,
                cpu_util_pct: 25.0,
                freq_ratio: 1.0,
                embodied_kg_total: 1000.0,
                lifespan_years: 4.0,
                resource_share: 1.0,
                io_bound_fraction: 0.60,
                monthly_requests: 1_000_000.0,
                monthly_payload_gb: 50.0,
                instance_type: None,
            },
        }
    }

    pub fn preset_names() -> &'static [&'static str] {
        &[
            "onprem",
            "aws-us-east-1",
            "aws-eu-west-3",
            "aws-eu-north-1",
            "aws-ap-south-1",
            "gcp-europe-north1",
            "gcp-europe-west2",
            "gcp-us-east4",
            "gcp-australia-southeast1",
            "gcp-northamerica-northeast1",
            "azure-eastus",
        ]
    }
}

/// Language energy & performance profile from Pereira et al. (normalized C = 1.00).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanguageEnergyProfile {
    pub language: String,
    pub execution_tier: String,
    pub energy_ratio_vs_c: f64,
    pub time_ratio_vs_c: f64,
    pub effective_workload_multiplier: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerPoint {
    pub utilization_pct: f64,
    pub label: String,
    pub cpu_watts_nominal: f64,
    pub cpu_watts_dvfs_eco: f64,
    pub total_it_watts_nominal: f64,
    pub facility_watts_nominal: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategorySavings {
    pub category: String,
    pub issues_count: usize,
    pub est_waste_reduction_pct: f64,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CarbonEstimateReport {
    #[serde(default)]
    pub provenance: serde_json::Value,
    pub profile: DeploymentProfile,
    pub ram_watts: f64,
    pub active_cpu_watts: f64,
    pub active_facility_watts: f64,
    pub idle_facility_watts: f64,
    pub idle_overhead_pct_of_peak: f64,
    pub utilization_curve: Vec<PowerPoint>,
    pub language_mix: Vec<LanguageEnergyProfile>,
    pub dominant_language_multiplier: f64,
    pub baseline_compute_kwh_year: f64,
    pub baseline_network_kwh_year: f64,
    pub baseline_total_kwh_year: f64,
    pub baseline_operational_kwh_year: f64,
    pub baseline_operational_co2_kg_year: f64,
    pub baseline_embodied_co2_kg_year: f64,
    pub baseline_total_co2_kg_year: f64,
    /// ISO/IEC 21031 Software Carbon Intensity: gCO2eq per 1,000 requests.
    pub baseline_sci_g_per_1k_req: f64,
    pub optimization_potential_pct: f64,
    pub optimized_total_kwh_year: f64,
    pub optimized_total_co2_kg_year: f64,
    pub optimized_sci_g_per_1k_req: f64,
    pub kwh_saved_year: f64,
    pub co2_saved_kg_year: f64,
    pub category_savings: Vec<CategorySavings>,
    #[serde(default)]
    pub arm_comparison: Option<InstanceMigrationAdvice>,
    #[serde(default)]
    pub region_comparison: Vec<RegionCarbonAlternative>,
}

impl DeploymentProfile {
    pub fn apply_instance(&mut self, sku: &str) -> anyhow::Result<CloudInstanceSpec> {
        let Some(spec) = lookup_instance_spec(sku) else {
            anyhow::bail!(
                "Unknown instance spec `{}`. Available SKUs: {}",
                sku,
                available_instance_names().join(", ")
            );
        };
        self.instance_type = Some(spec.instance_type.clone());
        self.min_watts = spec.min_watts;
        self.max_watts = spec.max_watts;
        self.ram_gb = spec.ram_gb;
        self.resource_share = spec.resource_share;
        self.embodied_kg_total = spec.embodied_kg_total;
        self.environment_kind = format!(
            "{} VM ({}, {} vCPU, {})",
            spec.provider, spec.instance_type, spec.vcpus, spec.arch
        );
        Ok(spec)
    }
}

/// Pereira et al. (SLE 2017) relative CPU-bound energy ratios vs C = 1.00.
pub fn language_energy_profile(lang: Language, io_bound_fraction: f64) -> LanguageEnergyProfile {
    let (tier, energy_ratio, time_ratio): (&str, f64, f64) = match lang {
        Language::C => ("Compiled (Native C Baseline)", 1.00, 1.00),
        Language::Rust => ("Compiled (Native/LLVM)", 1.03, 1.04),
        Language::Cpp => ("Compiled (Native C++)", 1.34, 1.56),
        Language::Java => ("Managed VM (HotSpot JIT)", 1.98, 1.89),
        Language::CSharp => ("Managed VM (.NET JIT)", 2.14, 1.56),
        Language::Kotlin => ("Managed JVM (Estimated)", 2.20, 2.05),
        Language::Dart => ("Compiled AOT / JIT (Flutter)", 2.10, 2.00),
        Language::Swift => ("Compiled (Native/ARC)", 2.37, 2.20),
        Language::Go => ("Compiled (Go GC Runtime)", 2.83, 3.23),
        Language::JavaScript => ("JIT Scripting (V8)", 6.52, 4.45),
        Language::TypeScript => ("Transpiled JIT (V8)", 21.50, 20.40),
        Language::Php => ("Interpreted Scripting", 29.75, 27.60),
        Language::Ruby => ("Interpreted Scripting (MRI)", 69.91, 59.34),
        Language::Python => ("Interpreted (CPython)", 75.88, 71.90),
        Language::Sql | Language::Shell | Language::Terraform => {
            ("Query / IaC / Orchestration", 1.25, 1.25)
        }
        Language::Html
        | Language::Vue
        | Language::Css
        | Language::Xml
        | Language::Kubernetes
        | Language::Dockerfile => ("Declarative / Network / IaC", 1.00, 1.00),
    };

    let io_frac = io_bound_fraction.clamp(0.0, 0.95);
    // Damped effective compute multiplier accounting for I/O wait time and shared idle power
    let cpu_component = 1.0 + (energy_ratio.max(1.0) - 1.0).powf(0.35) * 0.25;
    let effective = round2((1.0 - io_frac) * cpu_component + io_frac * 1.0);

    LanguageEnergyProfile {
        language: lang.display_name().to_string(),
        execution_tier: tier.to_string(),
        energy_ratio_vs_c: energy_ratio,
        time_ratio_vs_c: time_ratio,
        effective_workload_multiplier: effective,
    }
}

/// Computes CPU power (Watts) with DVFS CMOS scaling:
/// P(u, f) = P_idle + u * (P_max - P_idle) * f^2.4
/// (reflecting P_dyn proportional to C * V^2 * f where voltage scales sub-linearly with frequency f).
pub fn cpu_watts_at(profile: &DeploymentProfile, util_pct: f64, freq_ratio: f64) -> f64 {
    let u = (util_pct / 100.0).clamp(0.0, 1.0);
    let f = freq_ratio.clamp(0.3, 1.3);
    let dynamic_span = (profile.max_watts - profile.min_watts).max(0.0);
    profile.min_watts + u * dynamic_span * f.powf(2.4)
}

/// Estimates operational + embodied kWh, CO2, ISO 21031 SCI, idle-vs-peak curve, and remediation savings.
pub fn estimate_carbon_impact(
    report: &ScanReport,
    profile: &DeploymentProfile,
) -> CarbonEstimateReport {
    let ram_watts = profile.ram_gb.max(0.0) * CCF_RAM_WATTS_PER_GB;
    let active_cpu_watts = cpu_watts_at(profile, profile.cpu_util_pct, profile.freq_ratio);
    let active_it_watts = active_cpu_watts + ram_watts;
    let idle_it_watts = profile.min_watts + ram_watts;
    let peak_it_watts = profile.max_watts + ram_watts;

    let active_facility_watts = round2(active_it_watts * profile.pue);
    let idle_facility_watts = round2(idle_it_watts * profile.pue);
    let idle_overhead_pct_of_peak = if peak_it_watts > 0.0 {
        round2((idle_it_watts / peak_it_watts) * 100.0)
    } else {
        0.0
    };

    let curve_points = [
        (0.0, "Idle (0%)"),
        (15.0, "Low (15%)"),
        (35.0, "Moderate (35%)"),
        (50.0, "Balanced (50%)"),
        (75.0, "Heavy (75%)"),
        (100.0, "Peak (100%)"),
    ];
    let utilization_curve: Vec<PowerPoint> = curve_points
        .iter()
        .map(|&(u, label)| {
            let nom = cpu_watts_at(profile, u, 1.0);
            let eco = cpu_watts_at(profile, u, 0.75);
            let total_it = nom + ram_watts;
            PowerPoint {
                utilization_pct: u,
                label: label.to_string(),
                cpu_watts_nominal: round2(nom),
                cpu_watts_dvfs_eco: round2(eco),
                total_it_watts_nominal: round2(total_it),
                facility_watts_nominal: round2(total_it * profile.pue),
            }
        })
        .collect();

    // Language mix observed in findings (or fallback neutral baseline)
    let mut lang_counts: HashMap<Language, usize> = HashMap::new();
    for issue in &report.issues {
        *lang_counts.entry(issue.language).or_insert(0) += 1;
    }
    let mut language_mix: Vec<LanguageEnergyProfile> = lang_counts
        .keys()
        .map(|&l| language_energy_profile(l, profile.io_bound_fraction))
        .collect();
    language_mix.sort_by(|a, b| {
        b.energy_ratio_vs_c
            .partial_cmp(&a.energy_ratio_vs_c)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let dominant_language_multiplier = if lang_counts.is_empty() {
        1.0
    } else {
        let total: usize = lang_counts.values().sum();
        let weighted: f64 = lang_counts
            .iter()
            .map(|(&lang, &cnt)| {
                language_energy_profile(lang, profile.io_bound_fraction)
                    .effective_workload_multiplier
                    * (cnt as f64)
            })
            .sum();
        round2(weighted / (total as f64))
    };

    // Baseline annual operational & embodied footprint
    let baseline_compute_kwh_year = round2((active_facility_watts * HOURS_PER_YEAR) / 1000.0);
    let annual_gb = profile.monthly_payload_gb.max(0.0) * 12.0;
    let baseline_network_kwh_year = round2(annual_gb * SWDM4_TOTAL_KWH_PER_GB);
    let baseline_total_kwh_year = round2(baseline_compute_kwh_year + baseline_network_kwh_year);

    let net_op_kwh_year = annual_gb * SWDM4_OP_KWH_PER_GB;
    let net_emb_co2_kg_year =
        ((annual_gb * SWDM4_EMBODIED_KWH_PER_GB) * profile.carbon_intensity_g_kwh) / 1000.0;

    let baseline_operational_co2_kg_year =
        ((baseline_compute_kwh_year + net_op_kwh_year) * profile.carbon_intensity_g_kwh) / 1000.0;
    let hardware_embodied_yr = if profile.lifespan_years > 0.0 {
        (profile.embodied_kg_total / profile.lifespan_years)
            * profile.resource_share.clamp(0.001, 1.0)
    } else {
        0.0
    };
    let baseline_embodied_co2_kg_year = hardware_embodied_yr + net_emb_co2_kg_year;
    let baseline_total_co2_kg_year =
        baseline_operational_co2_kg_year + baseline_embodied_co2_kg_year;

    let annual_requests_k = profile.monthly_requests * 12.0 / 1000.0;
    let baseline_sci_g_per_1k_req =
        round2((baseline_total_co2_kg_year * 1000.0) / annual_requests_k);

    // Estimate reducible waste percentages conservatively per finding category
    let category_savings = compute_category_savings(report);
    let (cpu_pct, sql_pct, net_pct, infra_pct) = summarize_bucket_savings(report);

    let dynamic_share = if active_cpu_watts > 0.0 {
        (active_cpu_watts - profile.min_watts).max(0.0) / active_it_watts.max(1.0)
    } else {
        0.0
    };
    let idle_share = 1.0 - dynamic_share;

    let compute_savings_frac = (dynamic_share * (cpu_pct * 0.65 + sql_pct * 0.50).min(0.55)
        + idle_share * (infra_pct * 0.70).min(0.40))
    .min(0.55);
    let network_savings_frac = net_pct.min(0.60);

    let kwh_saved_compute = baseline_compute_kwh_year * compute_savings_frac;
    let kwh_saved_net = baseline_network_kwh_year * network_savings_frac;
    let kwh_saved_year = round2(kwh_saved_compute + kwh_saved_net);
    let optimized_total_kwh_year = round2((baseline_total_kwh_year - kwh_saved_year).max(0.0));

    let op_co2_saved = (kwh_saved_compute * profile.carbon_intensity_g_kwh) / 1000.0
        + (annual_gb * network_savings_frac * SWDM4_OP_KWH_PER_GB * profile.carbon_intensity_g_kwh)
            / 1000.0;
    let emb_co2_saved = hardware_embodied_yr * (infra_pct * 0.50).min(0.35)
        + ((annual_gb
            * network_savings_frac
            * SWDM4_EMBODIED_KWH_PER_GB
            * profile.carbon_intensity_g_kwh)
            / 1000.0);
    let co2_saved_kg_year = round2((op_co2_saved + emb_co2_saved).min(baseline_total_co2_kg_year));
    let optimized_total_co2_kg_year =
        round2((baseline_total_co2_kg_year - co2_saved_kg_year).max(0.0));
    let optimized_sci_g_per_1k_req =
        round2((optimized_total_co2_kg_year * 1000.0) / annual_requests_k);

    let optimization_potential_pct = if baseline_total_co2_kg_year > 0.0 {
        round2((co2_saved_kg_year / baseline_total_co2_kg_year) * 100.0)
    } else {
        0.0
    };

    let arm_comparison = profile
        .instance_type
        .as_deref()
        .and_then(lookup_instance_spec)
        .and_then(|cur| {
            let alt_sku = cur.arm_alternative.as_ref()?;
            let alt_spec = lookup_instance_spec(alt_sku)?;
            let mut alt_profile = profile.clone();
            alt_profile.apply_instance(&alt_spec.instance_type).ok()?;
            let alt_est = estimate_carbon_core(report, &alt_profile, false);
            let saved = round2((baseline_total_co2_kg_year - alt_est.0).max(0.0));
            let red_pct = if baseline_total_co2_kg_year > 0.0 {
                round2((saved / baseline_total_co2_kg_year) * 100.0)
            } else {
                0.0
            };
            Some(InstanceMigrationAdvice {
                current_instance: cur.instance_type,
                current_arch: cur.arch,
                recommended_instance: alt_spec.instance_type,
                recommended_arch: alt_spec.arch,
                current_co2_kg_year: baseline_total_co2_kg_year,
                recommended_co2_kg_year: alt_est.0,
                co2_saved_kg_year: saved,
                reduction_pct: red_pct,
            })
        });

    let region_comparison: Vec<RegionCarbonAlternative> = [
        "aws-eu-north-1",
        "gcp-europe-north1",
        "aws-eu-west-3",
        "aws-us-east-1",
        "aws-ap-south-1",
    ]
    .iter()
    .map(|name| {
        let mut rp = profile.clone();
        let preset = DeploymentProfile::from_preset(name);
        rp.profile_name = preset.profile_name.clone();
        rp.grid_region = preset.grid_region.clone();
        rp.carbon_intensity_g_kwh = preset.carbon_intensity_g_kwh;
        rp.pue = preset.pue;
        let (co2, _) = estimate_carbon_core(report, &rp, false);
        let delta_pct = if baseline_total_co2_kg_year > 0.0 {
            round2(((co2 - baseline_total_co2_kg_year) / baseline_total_co2_kg_year) * 100.0)
        } else {
            0.0
        };
        RegionCarbonAlternative {
            profile_name: rp.profile_name,
            region_label: rp.grid_region,
            carbon_intensity_g_kwh: rp.carbon_intensity_g_kwh,
            pue: rp.pue,
            annual_total_co2_kg: co2,
            delta_pct_vs_current: delta_pct,
        }
    })
    .collect();

    CarbonEstimateReport {
        provenance: serde_json::json!({"methodology":"ecoscan-1","basis":"modeled","period":"8760 hours","functional_unit":"1000 requests","annual_units":annual_requests_k,"boundary":"allocated server, PUE, hardware manufacturing and modeled data transfer","grid_source":profile.grid_source.as_deref().unwrap_or("built-in preset"),"grid_observed_at":null,"calculated_at":chrono::Utc::now().to_rfc3339(),"savings":"hypothetical scenario, no measured reduction"}),
        profile: profile.clone(),
        ram_watts: round2(ram_watts),
        active_cpu_watts: round2(active_cpu_watts),
        active_facility_watts,
        idle_facility_watts,
        idle_overhead_pct_of_peak,
        utilization_curve,
        language_mix,
        dominant_language_multiplier,
        baseline_compute_kwh_year,
        baseline_network_kwh_year,
        baseline_total_kwh_year,
        baseline_operational_kwh_year: baseline_compute_kwh_year + net_op_kwh_year,
        baseline_operational_co2_kg_year,
        baseline_embodied_co2_kg_year,
        baseline_total_co2_kg_year,
        baseline_sci_g_per_1k_req,
        optimization_potential_pct,
        optimized_total_kwh_year,
        optimized_total_co2_kg_year,
        optimized_sci_g_per_1k_req,
        kwh_saved_year,
        co2_saved_kg_year,
        category_savings,
        arm_comparison,
        region_comparison,
    }
}

fn estimate_carbon_core(
    _report: &ScanReport,
    profile: &DeploymentProfile,
    _dummy: bool,
) -> (f64, f64) {
    let ram_watts = profile.ram_gb.max(0.0) * CCF_RAM_WATTS_PER_GB;
    let active_cpu_watts = cpu_watts_at(profile, profile.cpu_util_pct, profile.freq_ratio);
    let active_facility_watts = (active_cpu_watts + ram_watts) * profile.pue;
    let compute_kwh_yr = (active_facility_watts * HOURS_PER_YEAR) / 1000.0;
    let annual_gb = profile.monthly_payload_gb.max(0.0) * 12.0;
    let net_op_kwh_yr = annual_gb * SWDM4_OP_KWH_PER_GB;
    let net_emb_co2 =
        ((annual_gb * SWDM4_EMBODIED_KWH_PER_GB) * profile.carbon_intensity_g_kwh) / 1000.0;
    let op_co2 = ((compute_kwh_yr + net_op_kwh_yr) * profile.carbon_intensity_g_kwh) / 1000.0;
    let hw_emb = if profile.lifespan_years > 0.0 {
        (profile.embodied_kg_total / profile.lifespan_years)
            * profile.resource_share.clamp(0.001, 1.0)
    } else {
        0.0
    };
    (
        round2(op_co2 + hw_emb + net_emb_co2),
        round2(compute_kwh_yr),
    )
}

fn severity_weight(sev: Severity) -> f64 {
    match sev {
        Severity::Critical => 0.08,
        Severity::Major => 0.045,
        Severity::Minor => 0.02,
        Severity::Info => 0.008,
    }
}

fn summarize_bucket_savings(report: &ScanReport) -> (f64, f64, f64, f64) {
    let mut cpu = 0.0;
    let mut sql = 0.0;
    let mut net = 0.0;
    let mut infra = 0.0;

    for issue in &report.issues {
        let w = severity_weight(issue.severity);
        match issue.category {
            IssueCategory::AlgorithmCpu | IssueCategory::ErrorHandling => cpu += w,
            IssueCategory::DatabaseSql => sql += w,
            IssueCategory::NetworkPayload | IssueCategory::WebDomCss | IssueCategory::AiCompute => {
                net += w
            }
            IssueCategory::CloudContainer
            | IssueCategory::MemoryLeak
            | IssueCategory::MobileBattery => infra += w,
        }
    }
    (cpu.min(0.45), sql.min(0.45), net.min(0.55), infra.min(0.40))
}

fn compute_category_savings(report: &ScanReport) -> Vec<CategorySavings> {
    let mut counts: HashMap<IssueCategory, (usize, f64)> = HashMap::new();
    for issue in &report.issues {
        let entry = counts.entry(issue.category).or_insert((0, 0.0));
        entry.0 += 1;
        entry.1 += severity_weight(issue.severity) * 100.0;
    }

    let mut out: Vec<CategorySavings> = counts
        .into_iter()
        .map(|(cat, (cnt, raw_pct))| {
            let notes = match cat {
                IssueCategory::DatabaseSql => {
                    "Fixes eliminate full table scans, missing WHERE predicates, and N+1 loops"
                }
                IssueCategory::AlgorithmCpu => {
                    "Hoists invariant calls, flattens nested loops, and eliminates busy-wait polling"
                }
                IssueCategory::NetworkPayload | IssueCategory::WebDomCss => {
                    "Cuts egress bytes per SWDM v4 (WebP/AVIF, lazy assets, caching headers, pruning deps)"
                }
                IssueCategory::AiCompute => {
                    "Reduces GPU/accelerator compute via inference batching, quantization, and no_grad"
                }
                IssueCategory::CloudContainer | IssueCategory::MemoryLeak => {
                    "Enables VM/pod consolidation, lowers RAM watt-hours, and shrinks idle server overhead"
                }
                IssueCategory::MobileBattery => {
                    "Prevents wakelock/sensor/display energy drain on end-user devices"
                }
                IssueCategory::ErrorHandling => {
                    "Prevents silent retry storms and cascade failures"
                }
            };
            CategorySavings {
                category: cat.label().to_string(),
                issues_count: cnt,
                est_waste_reduction_pct: round2(raw_pct.min(45.0)),
                notes: notes.to_string(),
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.est_waste_reduction_pct
            .partial_cmp(&a.est_waste_reduction_pct)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

/// Baseline or target workload scenario for `ecoscan compare`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioSpec {
    pub label: String,
    pub profile: String,
    pub instance: Option<String>,
    pub grid_intensity: Option<f64>,
    pub pue: Option<f64>,
    pub cpu_util_pct: Option<f64>,
    pub monthly_requests: Option<f64>,
    pub monthly_payload_gb: Option<f64>,
    pub language: Option<Language>,
}

/// Annualized energy, carbon, and ISO 21031 SCI output for one deployment scenario.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioMetrics {
    pub label: String,
    pub profile_name: String,
    pub instance_type: Option<String>,
    pub grid_region: String,
    pub language: Option<String>,
    pub language_multiplier: f64,
    pub carbon_intensity_g_kwh: f64,
    pub pue: f64,
    pub idle_facility_watts: f64,
    pub active_facility_watts: f64,
    pub annual_compute_kwh: f64,
    pub annual_network_kwh: f64,
    pub annual_total_kwh: f64,
    pub annual_operational_co2_kg: f64,
    pub annual_embodied_co2_kg: f64,
    pub annual_total_co2_kg: f64,
    pub sci_g_per_1k_req: f64,
}

/// Side-by-side comparison of baseline vs candidate scenario (`ecoscan compare`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioComparison {
    pub baseline: ScenarioMetrics,
    pub candidate: ScenarioMetrics,
    pub kwh_saved_year: f64,
    pub kwh_delta_pct: f64,
    pub co2_saved_kg_year: f64,
    pub co2_delta_pct: f64,
    pub sci_delta_g_per_1k_req: f64,
    pub sci_delta_pct: f64,
    pub equivalent_trees_year: f64,
    pub equivalent_car_km_year: f64,
}

/// Compares a baseline vs candidate cloud/region/instance/runtime scenario using CCF + SCI + SWDM v4.
pub fn compare_deployment_scenarios(
    baseline_spec: &ScenarioSpec,
    candidate_spec: &ScenarioSpec,
) -> anyhow::Result<ScenarioComparison> {
    let base_io = DeploymentProfile::from_preset(&baseline_spec.profile).io_bound_fraction;
    let base_lang_mult = baseline_spec
        .language
        .map(|l| language_energy_profile(l, base_io).effective_workload_multiplier)
        .unwrap_or(1.0);
    let cand_io = DeploymentProfile::from_preset(&candidate_spec.profile).io_bound_fraction;
    let cand_lang_mult = candidate_spec
        .language
        .map(|l| language_energy_profile(l, cand_io).effective_workload_multiplier)
        .unwrap_or(1.0);

    let cand_relative_scale =
        if baseline_spec.language.is_some() || candidate_spec.language.is_some() {
            (cand_lang_mult / base_lang_mult.max(0.01)).clamp(0.02, 50.0)
        } else {
            1.0
        };

    let baseline = evaluate_scenario_metrics(baseline_spec, base_lang_mult, 1.0)?;
    let candidate = evaluate_scenario_metrics(candidate_spec, cand_lang_mult, cand_relative_scale)?;

    let kwh_saved_year = round2(baseline.annual_total_kwh - candidate.annual_total_kwh);
    let kwh_delta_pct = relative_pct(candidate.annual_total_kwh, baseline.annual_total_kwh);
    let co2_saved_kg_year = round2(baseline.annual_total_co2_kg - candidate.annual_total_co2_kg);
    let co2_delta_pct = relative_pct(candidate.annual_total_co2_kg, baseline.annual_total_co2_kg);
    let sci_delta_g_per_1k_req = round2(candidate.sci_g_per_1k_req - baseline.sci_g_per_1k_req);
    let sci_delta_pct = relative_pct(candidate.sci_g_per_1k_req, baseline.sci_g_per_1k_req);
    let equivalent_trees_year = round2(co2_saved_kg_year / 21.77);
    let equivalent_car_km_year = round2(co2_saved_kg_year / 0.12);

    Ok(ScenarioComparison {
        baseline,
        candidate,
        kwh_saved_year,
        kwh_delta_pct,
        co2_saved_kg_year,
        co2_delta_pct,
        sci_delta_g_per_1k_req,
        sci_delta_pct,
        equivalent_trees_year,
        equivalent_car_km_year,
    })
}

fn evaluate_scenario_metrics(
    spec: &ScenarioSpec,
    language_multiplier: f64,
    compute_scale: f64,
) -> anyhow::Result<ScenarioMetrics> {
    let mut profile = DeploymentProfile::from_preset(&spec.profile);
    if let Some(ref sku) = spec.instance {
        profile.apply_instance(sku)?;
    }
    if let Some(intensity) = spec.grid_intensity {
        profile.carbon_intensity_g_kwh = intensity.max(0.0);
    }
    if let Some(pue) = spec.pue {
        profile.pue = pue.max(1.0);
    }
    if let Some(util) = spec.cpu_util_pct {
        profile.cpu_util_pct = util.clamp(0.0, 100.0);
    }
    if let Some(reqs) = spec.monthly_requests {
        profile.monthly_requests = reqs.max(1.0);
    }
    if let Some(gb) = spec.monthly_payload_gb {
        profile.monthly_payload_gb = gb.max(0.0);
    }

    let ram_watts = profile.ram_gb.max(0.0) * CCF_RAM_WATTS_PER_GB;
    let idle_cpu_watts = cpu_watts_at(&profile, 0.0, profile.freq_ratio);
    let active_cpu_watts = cpu_watts_at(&profile, profile.cpu_util_pct, profile.freq_ratio);
    let idle_facility_watts = round2((idle_cpu_watts + ram_watts) * profile.pue);
    let active_facility_watts = round2((active_cpu_watts + ram_watts) * profile.pue);

    let annual_compute_kwh =
        round2(((active_facility_watts * HOURS_PER_YEAR) / 1000.0) * compute_scale);
    let annual_gb = profile.monthly_payload_gb.max(0.0) * 12.0;
    let annual_network_kwh = round2(annual_gb * SWDM4_TOTAL_KWH_PER_GB);
    let annual_total_kwh = round2(annual_compute_kwh + annual_network_kwh);

    let net_op_kwh_yr = annual_gb * SWDM4_OP_KWH_PER_GB;
    let net_emb_co2 =
        ((annual_gb * SWDM4_EMBODIED_KWH_PER_GB) * profile.carbon_intensity_g_kwh) / 1000.0;
    let annual_operational_co2_kg =
        round2(((annual_compute_kwh + net_op_kwh_yr) * profile.carbon_intensity_g_kwh) / 1000.0);
    let hw_emb = if profile.lifespan_years > 0.0 {
        (profile.embodied_kg_total / profile.lifespan_years)
            * profile.resource_share.clamp(0.001, 1.0)
            * compute_scale
    } else {
        0.0
    };
    let annual_embodied_co2_kg = round2(hw_emb + net_emb_co2);
    let annual_total_co2_kg = round2(annual_operational_co2_kg + annual_embodied_co2_kg);
    let annual_requests_k = profile.monthly_requests * 12.0 / 1000.0;
    let sci_g_per_1k_req = round2((annual_total_co2_kg * 1000.0) / annual_requests_k);

    Ok(ScenarioMetrics {
        label: spec.label.clone(),
        profile_name: profile.profile_name,
        instance_type: profile.instance_type,
        grid_region: profile.grid_region,
        language: spec.language.map(|l| l.display_name().to_string()),
        language_multiplier: round2(language_multiplier),
        carbon_intensity_g_kwh: profile.carbon_intensity_g_kwh,
        pue: profile.pue,
        idle_facility_watts,
        active_facility_watts,
        annual_compute_kwh,
        annual_network_kwh,
        annual_total_kwh,
        annual_operational_co2_kg,
        annual_embodied_co2_kg,
        annual_total_co2_kg,
        sci_g_per_1k_req,
    })
}

fn relative_pct(candidate: f64, baseline: f64) -> f64 {
    if baseline.abs() < f64::EPSILON {
        0.0
    } else {
        round2(((candidate - baseline) / baseline) * 100.0)
    }
}

fn round2(val: f64) -> f64 {
    (val * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Issue, RuleSource, RuleStatus};
    use std::path::PathBuf;

    #[test]
    fn clean_repo_shows_zero_optimization_savings_and_valid_sci() {
        let report = ScanReport {
            coverage: Default::default(),
            version: "0.0.1".to_string(),
            root: PathBuf::from("src"),
            files_scanned: 10,
            lines_scanned: 1000,
            duration_ms: 5,
            eco_score: 100.0,
            eco_grade: "A+".to_string(),
            total_remediation_minutes: 0,
            issues: Vec::new(),
        };
        let profile = DeploymentProfile::from_preset("aws-eu-north-1");
        let est = estimate_carbon_impact(&report, &profile);
        assert_eq!(est.co2_saved_kg_year, 0.0);
        assert!(est.baseline_total_co2_kg_year > 0.0);
        assert!(est.baseline_sci_g_per_1k_req > 0.0);
        let mut low = profile.clone();
        low.monthly_requests = 1.0;
        let c = estimate_carbon_impact(&report, &low);
        let grams = c.baseline_operational_kwh_year * low.carbon_intensity_g_kwh
            + c.baseline_embodied_co2_kg_year * 1000.0;
        assert!((c.baseline_sci_g_per_1k_req - grams / 0.012).abs() < 0.0051);
    }

    #[test]
    fn dvfs_and_idle_power_curve_follow_physics() {
        let onprem = DeploymentProfile::from_preset("onprem");
        let nom_peak = cpu_watts_at(&onprem, 100.0, 1.0);
        let eco_peak = cpu_watts_at(&onprem, 100.0, 0.75);
        let idle = cpu_watts_at(&onprem, 0.0, 1.0);
        assert_eq!(idle, onprem.min_watts);
        assert!(nom_peak > eco_peak);
        assert!(eco_peak > idle);
    }

    #[test]
    fn issues_produce_bounded_carbon_and_kwh_savings() {
        let report = ScanReport {
            coverage: Default::default(),
            version: "0.0.1".to_string(),
            root: PathBuf::from("app"),
            files_scanned: 3,
            lines_scanned: 120,
            duration_ms: 2,
            eco_score: 60.0,
            eco_grade: "C".to_string(),
            total_remediation_minutes: 30,
            issues: vec![Issue {
                rule_id: "CAST-06".to_string(),
                creedengo_id: "CAST-06".to_string(),
                title: "SQL missing WHERE".to_string(),
                source: RuleSource::CastHighlight,
                category: IssueCategory::DatabaseSql,
                status: RuleStatus::Approved,
                severity: Severity::Major,
                language: Language::Python,
                file: PathBuf::from("app/db.py"),
                line: 4,
                column: 1,
                end_column: 20,
                snippet: "db.exec()".to_string(),
                message: "Missing WHERE".to_string(),
                impact: "Full scan".to_string(),
                recommendation: "Add WHERE".to_string(),
                remediation_cost: "10min".to_string(),
                remediation_minutes: 10,
                tags: vec!["sql".to_string()],
                pr_number: None,
                source_ref: "https://doc.casthighlight.com/greenpatterns/".to_string(),
            }],
        };
        let profile = DeploymentProfile::from_preset("onprem");
        let est = estimate_carbon_impact(&report, &profile);
        assert!(est.kwh_saved_year > 0.0);
        assert!(est.co2_saved_kg_year > 0.0);
        assert!(est.optimized_total_co2_kg_year < est.baseline_total_co2_kg_year);
        assert!(est.optimized_sci_g_per_1k_req < est.baseline_sci_g_per_1k_req);
    }

    #[test]
    fn compare_scenarios_quantifies_region_instance_and_language_reductions() {
        let base = ScenarioSpec {
            label: "Baseline (AWS US x86 + Python)".into(),
            profile: "aws-us-east-1".into(),
            instance: Some("m6i.xlarge".into()),
            grid_intensity: None,
            pue: None,
            cpu_util_pct: None,
            monthly_requests: None,
            monthly_payload_gb: None,
            language: Some(Language::Python),
        };
        let target = ScenarioSpec {
            label: "Target (AWS Sweden ARM + Rust)".into(),
            profile: "aws-eu-north-1".into(),
            instance: Some("m7g.xlarge".into()),
            grid_intensity: None,
            pue: None,
            cpu_util_pct: None,
            monthly_requests: None,
            monthly_payload_gb: None,
            language: Some(Language::Rust),
        };
        let cmp = compare_deployment_scenarios(&base, &target).unwrap();
        assert!(cmp.kwh_saved_year > 0.0);
        assert!(cmp.co2_saved_kg_year > 0.0);
        assert!(cmp.co2_delta_pct < -80.0);
        assert!(cmp.candidate.sci_g_per_1k_req < cmp.baseline.sci_g_per_1k_req);
    }
}
