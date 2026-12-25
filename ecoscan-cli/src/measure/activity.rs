//! Observations describe allocated resources. A change in desired replicas is
//! neither a change in powered hosts nor a measurement of avoided electricity.
use super::*;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Activity {
    pub evidence: String,
    pub idle_replicas: u32,
    pub idle_facility_kwh: Option<f64>,
    pub desired: Option<u32>,
    pub ready: Option<u32>,
    pub powered_hosts: Option<u32>,
    pub alternative: Option<Alternative>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Alternative {
    pub evidence: String,
    pub same_work_and_service_constraints: bool,
    pub facility_kwh: f64,
}

#[derive(Default, Serialize)]
pub(super) struct Observations {
    replica_hours: f64,
    idle_replica_hours: f64,
    desired_below_actual_hours: f64,
    desired_observed_hours: f64,
    actual_decreases: usize,
    host_comparable_boundaries: usize,
    powered_host_decreases: usize,
    idle_kwh_known: f64,
    idle_operational_g_known: f64,
    idle_replica_hours_without_energy_split: f64,
    eligible_alternative_hours: f64,
    signed_kwh_difference: Option<f64>,
    signed_operational_g_difference: Option<f64>,
}

impl Observations {
    pub(super) fn record(
        &mut self,
        slot: &Interval,
        previous: Option<&Interval>,
        hours: f64,
        kwh: f64,
        intensity: f64,
    ) -> Result<Value> {
        let a = slot
            .activity
            .as_ref()
            .context("Supply activity for every interval of this component")?;
        present(&[&a.evidence])?;
        ensure!(
            a.idle_replicas <= slot.replicas,
            "Idle count exceeds allocated replicas"
        );
        ensure!(
            a.ready.is_none_or(|r| r <= slot.replicas),
            "Ready count exceeds actual replicas"
        );
        let idle_hours = hours * f64::from(a.idle_replicas);
        self.replica_hours += hours * f64::from(slot.replicas);
        self.idle_replica_hours += idle_hours;
        // Only the endpoints are identifiable without a per-resource energy split.
        let idle = match (a.idle_replicas, a.idle_facility_kwh) {
            (0, _) => Some(0.),
            (n, _) if n == slot.replicas => Some(kwh),
            (_, value) => value,
        };
        if let Some(value) = a.idle_facility_kwh {
            ensure!(
                quantity(value)? <= kwh && idle == Some(value),
                "Idle allocation must agree with the idle count and component kWh"
            );
        }
        if let Some(value) = idle {
            self.idle_kwh_known = quantity(self.idle_kwh_known + value)?;
            self.idle_operational_g_known =
                quantity(self.idle_operational_g_known + value * intensity)?;
        } else {
            self.idle_replica_hours_without_energy_split += idle_hours;
        }

        if let Some(desired) = a.desired {
            self.desired_observed_hours += hours;
            if desired < slot.replicas {
                self.desired_below_actual_hours += hours;
            }
        }
        let replica_delta = previous.map(|p| i64::from(slot.replicas) - i64::from(p.replicas));
        let host_delta = previous
            .and_then(|p| p.activity.as_ref()?.powered_hosts)
            .zip(a.powered_hosts)
            .map(|(before, after)| i64::from(after) - i64::from(before));
        self.actual_decreases += usize::from(replica_delta.is_some_and(|n| n < 0));
        self.host_comparable_boundaries += usize::from(host_delta.is_some());
        self.powered_host_decreases += usize::from(host_delta.is_some_and(|n| n < 0));

        let mut delta = None;
        if let Some(other) = &a.alternative {
            present(&[&other.evidence])?;
            let difference = kwh - quantity(other.facility_kwh)?;
            if other.same_work_and_service_constraints {
                ensure!(
                    other.facility_kwh == 0. || !slot.supplies.is_empty(),
                    "Need a supply factor to evaluate an alternative with positive energy"
                );
                // Include regressions in the sum. Clipping them would overstate savings.
                let grams = difference * intensity;
                let energy_sum = self.signed_kwh_difference.unwrap_or_default() + difference;
                let grams_sum = self.signed_operational_g_difference.unwrap_or_default() + grams;
                ensure!(
                    energy_sum.is_finite() && grams_sum.is_finite(),
                    "Alternative overflow"
                );
                self.eligible_alternative_hours += hours;
                self.signed_kwh_difference = Some(energy_sum);
                self.signed_operational_g_difference = Some(grams_sum);
                delta = Some(difference);
            }
        }
        Ok(json!({
            "idle_replica_hours": idle_hours,
            "idle_kwh": idle,
            "idle_operational_g": idle.map(|e| e * intensity),
            "replica_delta": replica_delta,
            "powered_host_delta": host_delta,
            "signed_kwh_difference": delta,
            "signed_operational_g_difference": delta.map(|d| d * intensity)
        }))
    }
}
