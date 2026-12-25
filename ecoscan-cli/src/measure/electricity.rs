//! Evidence coverage and conservative bounds for actual time windows.
use super::*;
use std::collections::BTreeMap;

impl Energy {
    fn method(&self) -> &'static str {
        match self {
            Self::Facility { .. } => "facility",
            Self::It { .. } => "it",
            Self::Meter { .. } => "meter",
            Self::Power { .. } => "power",
            Self::Linear { .. } => "linear",
            Self::Shared { .. } => "shared",
            Self::Bandwidth { .. } => "bandwidth",
            Self::Network { .. } => "network",
            Self::Kepler { .. } => "kepler",
            Self::Codecarbon { .. } => "codecarbon",
        }
    }
}

#[derive(Default)]
pub(super) struct Electricity {
    by_method: BTreeMap<&'static str, f64>,
    by_source: BTreeMap<String, f64>,
    missing_energy: usize,
    missing_factors: usize,
    energy: [f64; 2],
    operational: [f64; 2],
}

impl Electricity {
    pub(super) fn add(&mut self, slot: &Interval, kwh: f64) -> Result<()> {
        let error = quantity(slot.energy_error_kwh.unwrap_or_default())?;
        if slot.replicas == 0 {
            ensure!(
                error == 0.,
                "Released capacity cannot have a positive energy error"
            );
            return Ok(());
        }
        *self.by_method.entry(slot.energy.method()).or_default() += kwh;
        self.missing_energy += usize::from(slot.energy_error_kwh.is_none());
        let bounds = [(kwh - error).max(0.), quantity(kwh + error)?];
        for (sum, v) in self.energy.iter_mut().zip(bounds) {
            *sum = quantity(*sum + v)?;
        }
        ensure!(
            bounds[1] == 0. || !slot.supplies.is_empty(),
            "Positive energy upper bound needs supply factors"
        );
        for s in &slot.supplies {
            let share = s.percent / 100.;
            *self
                .by_source
                .entry(s.source.trim().to_owned())
                .or_default() += kwh * share;
            let factor_error = quantity(s.intensity_error_g_per_kwh.unwrap_or_default())?;
            self.missing_factors +=
                usize::from(bounds[1] > 0. && s.intensity_error_g_per_kwh.is_none());
            let factors = [
                (s.g_per_kwh - factor_error).max(0.),
                quantity(s.g_per_kwh + factor_error)?,
            ];
            for (i, sum) in self.operational.iter_mut().enumerate() {
                *sum = quantity(*sum + bounds[i] * share * factors[i])?;
            }
        }
        Ok(())
    }

    pub(super) fn report(self, kwh: f64, seconds: f64) -> Result<Value> {
        let energy_known = self.missing_energy == 0;
        Ok(json!({
            "by_method_kwh":self.by_method, "by_source_kwh":self.by_source,
            "mean_watts": quantity(kwh*3_600_000./seconds)?,
            "intervals_missing_energy_error":self.missing_energy,
            "supplies_missing_intensity_error":self.missing_factors,
            "energy_bounds_kwh":energy_known.then_some(self.energy),
            "operational_bounds_g":(energy_known && self.missing_factors==0).then_some(self.operational),
            "bounds_basis":"Operator absolute errors with fixed supply shares. Sum of endpoint extremes, excluding embodied uncertainty."
        }))
    }
}
