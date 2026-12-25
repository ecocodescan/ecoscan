//! Explicit SCI inputs for a single boundary and measurement window.
use anyhow::{ensure, Result};
use clap::Args;
use serde::Serialize;

#[derive(Debug, Clone, Args, Serialize)]
pub struct Inputs {
    /// Send a measured requests window to a repository using ECOSCAN_API_URL and a user token
    #[arg(long,requires_all=["window_start","source_id","energy_error_kwh"])]
    #[serde(skip)]
    pub record_for: Option<String>,
    #[arg(long, requires = "record_for")]
    #[serde(skip)]
    pub window_start: Option<chrono::DateTime<chrono::Utc>>,
    /// Stable UUID for retries of this exact sample
    #[arg(long, requires = "record_for")]
    #[serde(skip)]
    pub source_id: Option<String>,
    #[arg(long)]
    pub energy_kwh: f64,
    #[arg(long)]
    pub grid_g_kwh: f64,
    /// Allocated embodied emissions in grams for this window
    #[arg(long)]
    pub embodied_g: f64,
    #[arg(long)]
    pub units: f64,
    #[arg(long)]
    pub unit: String,
    #[arg(long)]
    pub boundary: String,
    #[arg(long)]
    pub energy_source: String,
    #[arg(long)]
    pub grid_source: String,
    /// RFC3339 timestamp of the grid intensity observation
    #[arg(long)]
    pub observed_at: chrono::DateTime<chrono::Utc>,
    /// Optional absolute uncertainty supplied by the operator in kWh
    #[arg(long)]
    pub energy_error_kwh: Option<f64>,
}

impl Inputs {
    pub fn measurement(&self, repository: &str) -> Result<serde_json::Value> {
        self.calculate()?;
        ensure!(
            self.unit == "requests"
                && self.units >= 1.
                && self.units.fract() == 0.
                && self.window_start.is_some_and(|s| s < self.observed_at),
            "Use a preceding window start and whole requests"
        );
        let id = uuid::Uuid::parse_str(self.source_id.as_deref().unwrap_or_default())?;
        Ok(
            serde_json::json!({"sourceId":id.to_string(),"repository":repository,"windowStart":self.window_start,"measuredAt":self.observed_at,
        "boundary":self.boundary,"energySource":self.energy_source,"intensitySource":self.grid_source,"energyErrorKwh":self.energy_error_kwh,
        "energyKwh":self.energy_kwh,"gridGPerKwh":self.grid_g_kwh,"embodiedG":self.embodied_g,"requests":self.units}),
        )
    }
    pub fn calculate(&self) -> Result<serde_json::Value> {
        let error = self.energy_error_kwh.unwrap_or(0.);
        ensure!(
            [
                self.energy_kwh,
                self.grid_g_kwh,
                self.embodied_g,
                error,
                self.units
            ]
            .iter()
            .all(|v| v.is_finite() && *v >= 0.)
                && self.units > 0.
                && error <= self.energy_kwh,
            "Invalid SCI quantities"
        );
        ensure!(
            [
                &self.boundary,
                &self.energy_source,
                &self.unit,
                &self.grid_source
            ]
            .iter()
            .all(|s| !s.trim().is_empty()),
            "Specify the system boundary, unit and sources"
        );
        let rate = |e: f64| (e * self.grid_g_kwh + self.embodied_g) / self.units;
        ensure!(rate(self.energy_kwh + error).is_finite(), "SCI overflow");
        Ok(
            serde_json::json!({"methodology":"ecoscan-1","basis":"operator-supplied","inputs":self,"sci_g_per_unit":rate(self.energy_kwh),"energy_bounds_kwh":self.energy_error_kwh.map(|e|[self.energy_kwh-e,self.energy_kwh+e]),"energy_only_bounds_g_per_unit":self.energy_error_kwh.map(|e|[rate(self.energy_kwh-e),rate(self.energy_kwh+e)])}),
        )
    }
}

pub fn validate(p: &crate::carbon::DeploymentProfile) -> Result<()> {
    let inputs = [
        p.min_watts,
        p.max_watts,
        p.ram_gb,
        p.monthly_payload_gb,
        p.carbon_intensity_g_kwh,
        p.embodied_kg_total,
        p.pue,
        p.monthly_requests,
        p.lifespan_years,
        p.freq_ratio,
    ];
    ensure!(inputs.iter().all(|x| x.is_finite() && *x >= 0.)
        && p.pue>=1. && p.min_watts<=p.max_watts && p.monthly_requests>0. && p.lifespan_years>0.
        && (0.3..=1.3).contains(&p.freq_ratio) && (0.0..=100.0).contains(&p.cpu_util_pct)
        && (0.0..=0.95).contains(&p.io_bound_fraction) && p.resource_share>0. && p.resource_share<=1.,
        "Invalid profile. Check PUE, CPU, requests, watts, payload, intensity, frequency (0.3..1.3) and I/O fraction (0..0.95)");
    crate::carbon::check_totals(p)
}
