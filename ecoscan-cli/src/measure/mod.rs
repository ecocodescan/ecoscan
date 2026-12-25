//! Local, time-resolved inventory. No annualization, preset factors or rule multipliers.
mod activity;
mod electricity;
mod imports;
mod wizard;
pub mod workload;
use anyhow::{ensure, Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

type Time = DateTime<Utc>;

#[derive(Debug, Clone, clap::Args)]
pub struct Args {
    /// Read a completed inventory instead of answering the questionnaire
    #[arg(long)]
    pub input: Option<PathBuf>,
    /// Save validated answers to a new JSON file (telemetry paths relative to this file)
    #[arg(long, conflicts_with = "input")]
    pub save: Option<PathBuf>,
    /// Include idle, scaling and alternative-energy questions for compute components
    #[arg(long, conflicts_with = "input")]
    pub operations: bool,
    /// Ask for absolute energy and supply factor errors per interval
    #[arg(long, conflicts_with = "input")]
    pub uncertainty: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Inventory {
    boundary: String,
    exclusions: String,
    start: Time,
    end: Time,
    unit: String,
    completed: u64,
    count_source: String,
    components: Vec<Component>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Component {
    name: String,
    hosting: String,
    deployment: String,
    region: String,
    hardware: String,
    os: String,
    runtime: String,
    autoscaling: String,
    coverage: String,
    intervals: Vec<Interval>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Interval {
    end: Time,
    replicas: u32,
    energy_source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    energy_error_kwh: Option<f64>,
    energy: Energy,
    supplies: Vec<Supply>,
    embodied_source: String,
    embodied: Embodied,
    #[serde(skip_serializing_if = "Option::is_none")]
    activity: Option<activity::Activity>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Energy {
    // Already allocated fleet totals, including idle periods.
    Facility {
        kwh: f64,
    },
    It {
        kwh: f64,
        pue: f64,
    },
    // Fleet cumulative AC readings. PUE 1 when the meter already includes overhead.
    Meter {
        start_kwh: f64,
        end_kwh: f64,
        pue: f64,
    },
    // Per-replica whole IT average or calibrated whole-system power curve.
    Power {
        watts: f64,
        pue: f64,
    },
    Linear {
        idle_w: f64,
        peak_w: f64,
        load_pct: f64,
        pue: f64,
    },
    Shared {
        host_it_kwh: f64,
        idle_it_kwh: f64,
        reserved_share: f64,
        usage_share: f64,
        pue: f64,
    },
    Bandwidth {
        mean_mbps: f64,
        kwh_per_gb: f64,
    },
    // Separate non-overlapping network segment, fleet totals.
    Network {
        ingress_gb: f64,
        egress_gb: f64,
        kwh_per_gb: f64,
    },
    Kepler {
        file: PathBuf,
        max_gap_seconds: u32,
        distinct_by: Option<String>,
        pue: f64,
    },
    Codecarbon {
        file: PathBuf,
        run_id: String,
        run_start: Time,
        applied_pue: f64,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Embodied {
    Allocated {
        grams: f64,
    },
    Hardware {
        host_kg: f64,
        lifetime_hours: f64,
        share_per_replica: f64,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Supply {
    source: String,
    evidence: String,
    percent: f64,
    g_per_kwh: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    intensity_error_g_per_kwh: Option<f64>,
}

fn present(fields: &[&str]) -> Result<()> {
    ensure!(
        fields.iter().all(|s| !s.trim().is_empty()),
        "Blank field. Describe exclusions or unavailable metadata explicitly"
    );
    Ok(())
}
fn quantity(x: f64) -> Result<f64> {
    ensure!(
        x.is_finite() && x >= 0.,
        "Expected a finite nonnegative quantity, got {x}"
    );
    Ok(x)
}
fn overhead(pue: f64) -> Result<f64> {
    ensure!(pue.is_finite() && pue >= 1., "PUE must be at least 1");
    Ok(pue)
}

impl Inventory {
    fn read(file: &Path) -> Result<Self> {
        let input = fs::File::open(file).with_context(|| format!("Opening {}", file.display()))?;
        serde_json::from_reader(input).with_context(|| format!("Reading {}", file.display()))
    }

    fn calculate(&self, dir: &Path) -> Result<Value> {
        present(&[
            &self.boundary,
            &self.exclusions,
            &self.unit,
            &self.count_source,
        ])?;
        ensure!(
            self.start < self.end && self.completed <= 9_007_199_254_740_991,
            "Supply an increasing window and an exact completed-unit count"
        );
        ensure!(
            !self.components.is_empty(),
            "List the components in the boundary"
        );
        let mut electricity = electricity::Electricity::default();
        let mut imports = imports::Sources::new(dir);
        let mut names = HashSet::new();
        let (mut energy, mut operational, mut embodied) = (0., 0., 0.);
        let mut rows = vec![];
        let mut operations = serde_json::Map::new();
        for c in &self.components {
            present(&[
                &c.name,
                &c.hosting,
                &c.deployment,
                &c.region,
                &c.hardware,
                &c.os,
                &c.runtime,
                &c.autoscaling,
                &c.coverage,
            ])?;
            ensure!(
                names.insert(c.name.trim()),
                "Duplicate component {}",
                c.name
            );
            let mut start = self.start;
            let tracked = c.intervals.iter().any(|slot| slot.activity.is_some());
            let mut observations = activity::Observations::default();
            let mut previous = None;
            for slot in &c.intervals {
                let (e, o, m, supplies) = slot
                    .calculate(start, self.end, &mut imports)
                    .with_context(|| format!("{} from {start} to {}", c.name, slot.end))?;
                electricity.add(slot, e)?;
                let mut row = json!({"component":c.name,"supplies":supplies,"start":start,"end":slot.end,"kwh":e,
                    "operational_g":o,"embodied_g":m,"total_g":o+m});
                if tracked {
                    row["activity"] = observations
                        .record(
                            slot,
                            previous,
                            (slot.end - start).as_seconds_f64() / 3600.,
                            e,
                            slot.intensity()?,
                        )
                        .with_context(|| format!("{} activity from {start}", c.name))?;
                }
                rows.push(row);
                previous = Some(slot);
                energy += e;
                operational += o;
                embodied += m;
                start = slot.end;
            }
            if tracked {
                operations.insert(c.name.clone(), serde_json::to_value(observations)?);
            }
            ensure!(
                start == self.end,
                "{} must cover the complete window, including idle or off intervals",
                c.name
            );
        }
        let total = quantity(operational + embodied)?;
        ensure!(
            self.completed > 0 || !operations.is_empty(),
            "A zero-work window needs activity evidence. SCI is undefined without completed work"
        );
        let sci = (self.completed > 0).then(|| total / self.completed as f64);
        let per_1k = if self.unit == "requests" {
            sci.map(|rate| quantity(rate * 1000.)).transpose()?
        } else {
            None
        };
        Ok(
            json!({"methodology":"ecoscan-window-1","basis":"operator-supplied inventory",
            "electricity":electricity.report(energy,(self.end-self.start).as_seconds_f64())?,
            "joules_per_success":if self.completed>0 {Some(quantity(energy*3_600_000./self.completed as f64)?)}else{None},
            "inputs":self,"intervals":rows,"operations":operations,"energy_kwh":quantity(energy)?,"operational_g":operational,
            "embodied_g":embodied,"total_co2e_g":total,"sci_g_per_unit":sci,
            "sci_g_per_1k_requests":per_1k,"energy_weighted_g_per_kwh":if energy>0. {Some(quantity(operational/energy)?)} else {None}}),
        )
    }
}

impl Interval {
    fn intensity(&self) -> Result<f64> {
        quantity(
            self.supplies
                .iter()
                .map(|s| s.g_per_kwh * (s.percent / 100.))
                .sum(),
        )
    }

    fn calculate(
        &self,
        start: Time,
        end: Time,
        imports: &mut imports::Sources,
    ) -> Result<(f64, f64, f64, Vec<Value>)> {
        ensure!(
            start < self.end && self.end <= end,
            "Intervals must be ordered and inside the reporting window"
        );
        present(&[&self.energy_source, &self.embodied_source])?;
        let hours = (self.end - start).as_seconds_f64() / 3600.;
        let replica_hours = hours * self.replicas as f64;
        if self.replicas == 0 {
            ensure!(self.supplies.is_empty() && matches!(self.energy,Energy::Facility{kwh:0.}),
                "For a released component use zero facility kWh and no supplies. Include any remaining reserved resources separately");
        }
        let e = quantity(match &self.energy {
            Energy::Facility { kwh } => *kwh,
            Energy::It { kwh, pue } => quantity(*kwh)? * overhead(*pue)?,
            Energy::Meter {
                start_kwh,
                end_kwh,
                pue,
            } => {
                ensure!(
                    quantity(*end_kwh)? >= quantity(*start_kwh)?,
                    "Cumulative meter decreased. Split at reset or wrap."
                );
                (end_kwh - start_kwh) * overhead(*pue)?
            }
            Energy::Power { watts, pue } => {
                quantity(*watts)? * replica_hours * overhead(*pue)? / 1000.
            }
            Energy::Linear {
                idle_w,
                peak_w,
                load_pct,
                pue,
            } => {
                ensure!(
                    quantity(*idle_w)? <= quantity(*peak_w)? && (0.0..=100.).contains(load_pct),
                    "Invalid idle/peak power or load"
                );
                (idle_w + (peak_w - idle_w) * load_pct / 100.) * replica_hours * overhead(*pue)?
                    / 1000.
            }
            Energy::Shared {
                host_it_kwh,
                idle_it_kwh,
                reserved_share,
                usage_share,
                pue,
            } => {
                ensure!(
                    quantity(*idle_it_kwh)? <= quantity(*host_it_kwh)?
                        && (0.0..=1.).contains(reserved_share)
                        && (0.0..=1.).contains(usage_share),
                    "Check total/idle kWh and shared capacity fractions"
                );
                (idle_it_kwh * reserved_share + (host_it_kwh - idle_it_kwh) * usage_share)
                    * overhead(*pue)?
            }
            Energy::Bandwidth {
                mean_mbps,
                kwh_per_gb,
            } => quantity(*mean_mbps)? * hours * 3600. / 8000. * quantity(*kwh_per_gb)?,
            Energy::Network {
                ingress_gb,
                egress_gb,
                kwh_per_gb,
            } => (quantity(*ingress_gb)? + quantity(*egress_gb)?) * quantity(*kwh_per_gb)?,
            Energy::Kepler {
                file,
                max_gap_seconds,
                distinct_by,
                pue,
            } => {
                imports.kepler(
                    file,
                    start,
                    self.end,
                    *max_gap_seconds,
                    distinct_by.as_deref(),
                )? * overhead(*pue)?
            }
            Energy::Codecarbon {
                file,
                run_id,
                run_start,
                applied_pue,
            } => imports.codecarbon(
                file,
                run_id,
                *run_start,
                start,
                self.end,
                overhead(*applied_pue)?,
            )?,
        })?;
        let m = quantity(match self.embodied {
            Embodied::Allocated { grams } => grams,
            Embodied::Hardware {
                host_kg,
                lifetime_hours,
                share_per_replica,
            } => {
                ensure!(
                    quantity(lifetime_hours)? > 0.
                        && (0.0..=1.).contains(&share_per_replica)
                        && share_per_replica > 0.,
                    "Supply a positive lifetime and reserved share in (0,1]"
                );
                quantity(host_kg)? * 1000. * replica_hours / lifetime_hours * share_per_replica
            }
        })?;
        let mut share = 0.;
        let mut operational = 0.;
        let mut supplies = Vec::with_capacity(self.supplies.len());
        for s in &self.supplies {
            present(&[&s.source, &s.evidence])?;
            ensure!(
                s.percent > 0. && s.percent <= 100.,
                "Invalid supply percentage"
            );
            share += s.percent;
            let kwh = e * (s.percent / 100.);
            let grams = quantity(s.g_per_kwh)? * kwh;
            operational += grams;
            supplies.push(json!({"source":s.source,"kwh":kwh,"operational_g":grams}));
        }
        ensure!(
            (share - 100_f64).abs() < 1e-7 || (e == 0. && self.supplies.is_empty()),
            "Physical supply percentages must sum to 100, got {share}"
        );
        Ok((e, quantity(operational)?, m, supplies))
    }
}

pub fn run(args: Args) -> Result<Value> {
    let inv: Inventory = if let Some(file) = &args.input {
        Inventory::read(file)?
    } else {
        wizard::ask(args.operations, args.uncertainty)?
    };
    let dir = args
        .input
        .as_ref()
        .or(args.save.as_ref())
        .and_then(|p| p.parent())
        .unwrap_or(Path::new("."));
    let report = inv.calculate(dir)?;
    if let Some(path) = args.save {
        let mut f = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)?;
        f.write_all(&serde_json::to_vec_pretty(&inv)?)?;
    }
    Ok(report)
}
