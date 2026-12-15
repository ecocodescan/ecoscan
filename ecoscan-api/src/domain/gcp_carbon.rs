//! Google Cloud Platform (GCP) regional carbon intensity, PUE (`1.09`), and machine family profiles.
//!
//! Covers major enterprise banking hubs (London `europe-west2`, US East `us-east4`,
//! Sydney `australia-southeast1`, Hong Kong `asia-east2`, Zurich `europe-west6`, Finland `europe-north1`).

use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use utoipa::ToSchema;

/// Google Cloud trailing fleet Power Usage Effectiveness (2025/2026 Google Environmental Report).
pub const GCP_FLEET_PUE: f64 = 1.09;

/// GCP region sustainability and grid carbon intensity metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GcpRegionProfile {
    pub region: Cow<'static, str>,
    pub display_name: Cow<'static, str>,
    pub banking_hub: Cow<'static, str>,
    pub grid_carbon_intensity_g_kwh: f64,
    pub carbon_free_energy_pct: u8,
    pub pue: f64,
}

/// Response wrapper for `GET /api/v1/gcp/regions`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GcpRegionsResponse {
    pub provider: String,
    pub fleet_pue: f64,
    pub regions: Vec<GcpRegionProfile>,
}

/// Curated GCP regional carbon catalog tailored to global banking deployments.
pub const GCP_REGIONS: &[GcpRegionProfile] = &[
    GcpRegionProfile {
        region: Cow::Borrowed("northamerica-northeast1"),
        display_name: Cow::Borrowed("northamerica-northeast1 (Montreal)"),
        banking_hub: Cow::Borrowed("North America Green Hub"),
        grid_carbon_intensity_g_kwh: 12.0,
        carbon_free_energy_pct: 99,
        pue: GCP_FLEET_PUE,
    },
    GcpRegionProfile {
        region: Cow::Borrowed("europe-north1"),
        display_name: Cow::Borrowed("europe-north1 (Finland)"),
        banking_hub: Cow::Borrowed("EMEA Ultra-Low Carbon"),
        grid_carbon_intensity_g_kwh: 26.0,
        carbon_free_energy_pct: 97,
        pue: GCP_FLEET_PUE,
    },
    GcpRegionProfile {
        region: Cow::Borrowed("europe-west6"),
        display_name: Cow::Borrowed("europe-west6 (Zurich)"),
        banking_hub: Cow::Borrowed("Swiss Private Banking"),
        grid_carbon_intensity_g_kwh: 32.0,
        carbon_free_energy_pct: 94,
        pue: GCP_FLEET_PUE,
    },
    GcpRegionProfile {
        region: Cow::Borrowed("us-west1"),
        display_name: Cow::Borrowed("us-west1 (Oregon)"),
        banking_hub: Cow::Borrowed("US West Treasury"),
        grid_carbon_intensity_g_kwh: 78.0,
        carbon_free_energy_pct: 89,
        pue: GCP_FLEET_PUE,
    },
    GcpRegionProfile {
        region: Cow::Borrowed("europe-west1"),
        display_name: Cow::Borrowed("europe-west1 (Belgium)"),
        banking_hub: Cow::Borrowed("EU Clearing Hub"),
        grid_carbon_intensity_g_kwh: 145.0,
        carbon_free_energy_pct: 80,
        pue: GCP_FLEET_PUE,
    },
    GcpRegionProfile {
        region: Cow::Borrowed("europe-west2"),
        display_name: Cow::Borrowed("europe-west2 (London)"),
        banking_hub: Cow::Borrowed("UK Retail & Commercial (HSBC/Lloyds)"),
        grid_carbon_intensity_g_kwh: 162.0,
        carbon_free_energy_pct: 77,
        pue: GCP_FLEET_PUE,
    },
    GcpRegionProfile {
        region: Cow::Borrowed("us-east4"),
        display_name: Cow::Borrowed("us-east4 (Northern Virginia)"),
        banking_hub: Cow::Borrowed("US East Institutional (JPM/Citi/BofA)"),
        grid_carbon_intensity_g_kwh: 338.0,
        carbon_free_energy_pct: 61,
        pue: GCP_FLEET_PUE,
    },
    GcpRegionProfile {
        region: Cow::Borrowed("asia-southeast1"),
        display_name: Cow::Borrowed("asia-southeast1 (Singapore)"),
        banking_hub: Cow::Borrowed("APAC Wealth Hub"),
        grid_carbon_intensity_g_kwh: 390.0,
        carbon_free_energy_pct: 48,
        pue: GCP_FLEET_PUE,
    },
    GcpRegionProfile {
        region: Cow::Borrowed("us-central1"),
        display_name: Cow::Borrowed("us-central1 (Iowa)"),
        banking_hub: Cow::Borrowed("US Core Batch Compute"),
        grid_carbon_intensity_g_kwh: 410.0,
        carbon_free_energy_pct: 64,
        pue: GCP_FLEET_PUE,
    },
    GcpRegionProfile {
        region: Cow::Borrowed("australia-southeast1"),
        display_name: Cow::Borrowed("australia-southeast1 (Sydney)"),
        banking_hub: Cow::Borrowed("ANZ Banking (Westpac)"),
        grid_carbon_intensity_g_kwh: 540.0,
        carbon_free_energy_pct: 38,
        pue: GCP_FLEET_PUE,
    },
    GcpRegionProfile {
        region: Cow::Borrowed("asia-east2"),
        display_name: Cow::Borrowed("asia-east2 (Hong Kong)"),
        banking_hub: Cow::Borrowed("APAC Markets (HSBC HK)"),
        grid_carbon_intensity_g_kwh: 560.0,
        carbon_free_energy_pct: 32,
        pue: GCP_FLEET_PUE,
    },
];

/// Resolves a GCP region slug or display label to its canonical profile (defaulting to `europe-west2`).
pub fn resolve_gcp_region(raw: &str) -> &'static GcpRegionProfile {
    let needle = raw.trim().to_ascii_lowercase();
    GCP_REGIONS
        .iter()
        .find(|p| needle.starts_with(p.region.as_ref()) || needle.contains(p.region.as_ref()))
        .unwrap_or(&GCP_REGIONS[5]) // europe-west2 (London)
}

/// Estimates `(total_energy_kwh, avoidable_waste_kwh, co2_kg_yr, sci_g_per_1k_req)` on GCP
/// when a CLI caller omits explicit carbon metrics.
pub fn estimate_gcp_footprint(
    gcp_region: &str,
    machine_type: Option<&str>,
    files_scanned: i32,
    critical: i64,
    high: i64,
    medium: i64,
    low: i64,
) -> (i64, i64, f64, f64) {
    let profile = resolve_gcp_region(gcp_region);
    let base_watts = match machine_type.map(|m| m.to_ascii_lowercase()) {
        Some(ref m) if m.starts_with("c4a") || m.starts_with("t2a") => 9.5, // ARM64 Axion/Altra
        Some(ref m) if m.starts_with("e2") => 11.5,
        Some(ref m) if m.starts_with("c3") || m.starts_with("n2") => 14.5,
        _ => 12.8,
    };

    let scale_factor = ((files_scanned.max(1) as f64) / 40.0).clamp(0.8, 8.0);
    let annual_compute_kwh = (base_watts * profile.pue * 8.76) * scale_factor;
    let total_energy_kwh = annual_compute_kwh.round().max(120.0) as i64;

    let penalty_fraction = ((critical as f64) * 0.045
        + (high as f64) * 0.022
        + (medium as f64) * 0.010
        + (low as f64) * 0.004)
        .clamp(0.02, 0.45);
    let avoidable_waste_kwh = ((total_energy_kwh as f64) * penalty_fraction).round() as i64;

    let embodied_kg_yr = 28.5 * scale_factor;
    let operational_co2_kg_yr =
        ((total_energy_kwh as f64) * profile.grid_carbon_intensity_g_kwh) / 1000.0;
    let co2_kg_yr = ((operational_co2_kg_yr + embodied_kg_yr) * 10.0).round() / 10.0;

    // Normalized to 12M annual requests (~1M req/mo baseline)
    let sci_g_per_1k_req = (((co2_kg_yr * 1000.0) / 12_000.0) * 100.0).round() / 100.0;

    (
        total_energy_kwh,
        avoidable_waste_kwh,
        co2_kg_yr,
        sci_g_per_1k_req,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_gcp_regions_and_arm64_savings() {
        let lon = resolve_gcp_region("europe-west2");
        assert_eq!(lon.region, "europe-west2");
        assert_eq!(lon.pue, 1.09);

        let fallback = resolve_gcp_region("unknown-zone");
        assert_eq!(fallback.region, "europe-west2");

        let (x86_kwh, _, x86_co2, _) =
            estimate_gcp_footprint("us-east4", Some("n2-standard-4"), 80, 0, 2, 4, 2);
        let (arm_kwh, _, arm_co2, _) =
            estimate_gcp_footprint("us-east4", Some("c4a-standard-4"), 80, 0, 2, 4, 2);
        assert!(arm_kwh < x86_kwh);
        assert!(arm_co2 < x86_co2);
    }
}
