//! Compare implementations at one declared load point using the inventory engine.
//! Each row is a run, including failed service levels. No language coefficients.
use super::wizard::{read, yes};
use super::*;
use crate::savings::{self, Basis, Evidence};
use std::collections::HashMap;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Study {
    protocol: String,
    target_rps: u32,
    max_failure_percent: f64,
    max_p99_ms: f64,
    baseline: String,
    runs: Vec<Run>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    comparisons: Vec<Comparison>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Comparison {
    name: String,
    pairs: Vec<[String; 2]>,
    evidence: Evidence,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Run {
    name: String,
    inventory: PathBuf,
    evidence: String,
    offered: u64,
    p99_ms: f64,
    equivalent_results: bool,
    counters: Option<Counters>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Counters {
    scope: String,
    source: String,
    cpu: Option<Cpu>,
    memory: Option<Memory>,
    #[serde(skip_serializing_if = "Option::is_none")]
    activity: Option<std::collections::BTreeMap<ActivityMetric, u64>>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Cpu {
    cycles: u64,
    instructions: u64,
    busy_core_seconds: f64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Memory {
    ram_type: String,
    read_bytes: u64,
    write_bytes: u64,
    peak_resident_bytes: u64,
}

/// Diagnostics only. Counters may overlap a whole-server meter.
#[derive(Deserialize, Serialize, PartialEq, Eq, Ord, PartialOrd)]
#[serde(rename_all = "snake_case")]
enum ActivityMetric {
    CacheMisses,
    BranchMisses,
    ContextSwitches,
    AllocatedBytes,
    GcPauseMs,
    DiskReadBytes,
    DiskWriteBytes,
    NetworkRxBytes,
    NetworkTxBytes,
    Retransmissions,
    Retries,
    GpuMillijoules,
}

impl Counters {
    fn ask() -> Result<Self> {
        let scope = read("Counter scope and allocation, including excluded hosts and devices")?;
        let source = read("Counter sources, time alignment and validity evidence")?;
        let cpu = if yes("Have matched CPU counters? [yes/no]")? {
            Some(Cpu {
                cycles: read("Unhalted core cycles during the run")?,
                instructions: read("Retired instructions")?,
                busy_core_seconds: read("Corresponding busy core seconds summed across cores")?,
            })
        } else {
            None
        };
        let memory = if yes("Have matched memory counters? [yes/no]")? {
            Some(Memory {
                ram_type: read("RAM technology, channels, speed and configuration")?,
                read_bytes: read("Memory controller read bytes")?,
                write_bytes: read("Memory controller write bytes")?,
                peak_resident_bytes: read("Peak resident bytes for the workload")?,
            })
        } else {
            None
        };
        Ok(Self {
            scope,
            activity: None,
            source,
            cpu,
            memory,
        })
    }

    fn metrics(&self, seconds: f64, completed: f64) -> Result<Value> {
        present(&[&self.scope, &self.source])?;
        ensure!(
            self.cpu.is_some()
                || self.memory.is_some()
                || self.activity.as_ref().is_some_and(|m| !m.is_empty()),
            "Empty counters"
        );
        let mut metrics = json!({});
        if let Some(cpu) = &self.cpu {
            ensure!(
                cpu.cycles > 0 && quantity(cpu.busy_core_seconds)? > 0.,
                "Supply positive unhalted cycles and corresponding busy core seconds"
            );
            let cycles = cpu.cycles as f64;
            metrics["cpu"] = json!({
                "cycles_per_success": cycles / completed,
                "instructions_per_cycle": cpu.instructions as f64 / cycles,
                "busy_core_ms_per_success": quantity(cpu.busy_core_seconds * 1000. / completed)?,
                "mean_busy_cores": quantity(cpu.busy_core_seconds / seconds)?,
                "effective_ghz": quantity(cycles / cpu.busy_core_seconds / 1e9)?
            });
        }
        if let Some(memory) = &self.memory {
            present(&[&memory.ram_type])?;
            let bytes = memory.read_bytes as f64 + memory.write_bytes as f64;
            metrics["memory"] = json!({
                "ram_type": memory.ram_type,
                "traffic_bytes_per_success": bytes / completed,
                "mean_gb_per_second": bytes / seconds / 1e9,
                "peak_resident_bytes": memory.peak_resident_bytes
            });
        }
        if let Some(activity) = &self.activity {
            metrics["activity_per_success"] = json!(activity
                .iter()
                .map(|(key, value)| (key, *value as f64 / completed))
                .collect::<std::collections::BTreeMap<_, _>>());
        }
        Ok(metrics)
    }
}

#[derive(Serialize)]
struct ResultRow {
    name: String,
    successful_rps: f64,
    failure_percent: f64,
    meets_requirements: bool,
    electricity: Value,
    energy_kwh: f64,
    energy_error_j_per_success: Option<f64>,
    savings_j_per_success_vs_baseline: Option<f64>,
    joules_per_success: f64,
    ratio_to_baseline: Option<f64>,
    sci_g_per_1k_requests: f64,
    counters: Option<Value>,
    deployment: Vec<Value>,
}

impl Study {
    fn ask() -> Result<Self> {
        let mut study = Self {
            protocol: read("Shared traffic mix, dataset, warm-up, runtime controls, meter and success definition")?,
            target_rps: read("Target offered requests per second")?,
            max_failure_percent: read("Maximum failure percentage including dropped arrivals")?,
            max_p99_ms: read("Maximum allowed p99 latency in milliseconds")?,
            baseline: read("Name of the reference run")?,
            runs: Vec::new(),
            comparisons: Vec::new(),
        };
        loop {
            study.runs.push(Run {
                name: read("Unique run name including runtime and repetition")?,
                inventory: read("Saved measure input file for this run")?,
                evidence: read("Load trace, response checks, latency and energy evidence")?,
                offered: read("Total scheduled requests including drops")?,
                p99_ms: read("Observed end-to-end p99 in milliseconds")?,
                equivalent_results: yes(
                    "Equivalent business results under the shared protocol? [yes/no]",
                )?,
                counters: if yes("Include CPU or RAM counters? [yes/no]")? {
                    Some(Counters::ask()?)
                } else {
                    None
                },
            });
            if study.runs.len() >= 2 && !yes("Another run? [yes/no]")? {
                return Ok(study);
            }
        }
    }

    fn evaluate(&self, run: &Run, inv: &Inventory, dir: &Path) -> Result<ResultRow> {
        present(&[&run.name, &run.evidence])?;
        ensure!(
            inv.unit == "requests" && inv.completed > 0 && inv.completed <= run.offered,
            "Expected positive successful requests no greater than offered requests"
        );
        let duration = inv.end - inv.start;
        let seconds = duration.as_seconds_f64();
        ensure!(
            duration.subsec_nanos() == 0
                && duration.num_seconds() > 0
                && (duration.num_seconds() as u64).checked_mul(self.target_rps.into())
                    == Some(run.offered),
            "Use whole seconds and offered count equal to target RPS × seconds, including drops"
        );
        let report = inv.calculate(dir)?;
        let kwh = report["energy_kwh"]
            .as_f64()
            .context("Missing inventory energy")?;
        ensure!(kwh > 0., "A comparison requires positive energy");
        let completed = inv.completed as f64;
        let failure_percent = (run.offered - inv.completed) as f64 * 100. / run.offered as f64;
        let latency = quantity(run.p99_ms)?;
        let counters = run
            .counters
            .as_ref()
            .map(|c| c.metrics(seconds, completed))
            .transpose()?;
        let deployment = inv
            .components
            .iter()
            .map(|c| {
                json!({
                    "name":c.name, "runtime":c.runtime, "hardware":c.hardware, "os":c.os,
                    "hosting":c.hosting, "deployment":c.deployment, "region":c.region,
                    "coverage":c.coverage, "autoscaling":c.autoscaling
                })
            })
            .collect();
        Ok(ResultRow {
            name: run.name.clone(),
            successful_rps: completed / seconds,
            failure_percent,
            meets_requirements: run.equivalent_results
                && latency <= self.max_p99_ms
                && failure_percent <= self.max_failure_percent,
            electricity: report["electricity"].clone(),
            energy_kwh: kwh,
            energy_error_j_per_success: report["electricity"]["energy_bounds_kwh"][1]
                .as_f64()
                .map(|upper| quantity((upper - kwh).max(0.) * 3_600_000. / completed))
                .transpose()?,
            savings_j_per_success_vs_baseline: None,
            joules_per_success: quantity(kwh * 3_600_000. / completed)?,
            ratio_to_baseline: None,
            sci_g_per_1k_requests: report["sci_g_per_1k_requests"]
                .as_f64()
                .context("Missing request SCI")?,
            counters,
            deployment,
        })
    }
}

pub fn compare(path: Option<&Path>) -> Result<Value> {
    let study: Study = match path {
        Some(file) => serde_json::from_reader(fs::File::open(file)?)?,
        None => Study::ask()?,
    };
    present(&[&study.protocol, &study.baseline])?;
    ensure!(study.target_rps > 0 && quantity(study.max_p99_ms)? > 0.
        && (0.0..100.).contains(&study.max_failure_percent) && study.runs.len() >= 2,
        "Provide at least two runs, positive target RPS and p99 limit, and failure tolerance in [0,100)");
    let dir = path.and_then(Path::parent).unwrap_or(Path::new("."));
    let mut names = HashSet::new();
    let mut files = HashSet::new();
    let mut scope = None;
    let mut rows = Vec::new();
    for run in &study.runs {
        let file = dir.join(&run.inventory);
        ensure!(
            names.insert(run.name.trim()) && files.insert(file.canonicalize()?),
            "Give each run a distinct name and inventory"
        );
        let inv = Inventory::read(&file)?;
        let signature = (
            inv.boundary.clone(),
            inv.exclusions.clone(),
            inv.end - inv.start,
        );
        ensure!(
            *scope.get_or_insert_with(|| signature.clone()) == signature,
            "Use identical boundaries, exclusions and durations for every run"
        );
        let row = study
            .evaluate(
                run,
                &inv,
                file.parent().context("Missing inventory directory")?,
            )
            .with_context(|| format!("Run {}", run.name))?;
        rows.push(row);
    }
    let base = rows
        .iter()
        .find(|r| r.name == study.baseline)
        .context("Unknown baseline run")?;
    if base.meets_requirements && base.joules_per_success > 0. {
        let reference = base.joules_per_success;
        for row in &mut rows {
            if row.meets_requirements {
                row.ratio_to_baseline = Some(quantity(row.joules_per_success / reference)?);
                if row.name != study.baseline {
                    row.savings_j_per_success_vs_baseline =
                        Some(reference - row.joules_per_success);
                }
            }
        }
    }
    let lookup: HashMap<_, _> = rows.iter().map(|r| (r.name.as_str(), r)).collect();
    let mut labels = HashSet::new();
    let mut comparisons = Vec::new();
    for c in &study.comparisons {
        ensure!(labels.insert(c.name.trim()), "Duplicate comparison name");
        comparisons.push(c.analyze(&lookup)?);
    }
    Ok(json!({
        "methodology":"ecoscan-workload-1",
        "comparisons":comparisons,
        "inference": "Only explicit independent matched run pairs support intervals. Single differences describe these runs only.",
        "scope":"Deployment comparisons at one offered load. Verify protocol and meter equivalence independently.",
        "study":study, "runs":rows
    }))
}

impl Comparison {
    fn analyze(&self, runs: &HashMap<&str, &ResultRow>) -> Result<Value> {
        present(&[&self.name])?;
        ensure!(
            !self.pairs.is_empty(),
            "Name matched baseline and candidate runs"
        );
        let mut used = HashSet::new();
        let mut differences = Vec::new();
        let mut excluded = Vec::new();
        let mut error_sum = Some(0.);
        let mut blocked = None;
        let mut configurations = [None, None];
        for pair in &self.pairs {
            let mut found = Vec::new();
            for (side, name) in pair.iter().enumerate() {
                ensure!(
                    used.insert(name),
                    "Repeated run {name} within {}",
                    self.name
                );
                let row = *runs
                    .get(name.as_str())
                    .with_context(|| format!("Unknown run {name}"))?;
                let methods = &row.electricity["by_method_kwh"];
                for method in ["linear", "bandwidth", "network"] {
                    if methods[method].as_f64().is_some_and(|v| v > 0.) {
                        blocked = Some("includes_modeled_energy");
                    }
                }
                if matches!(self.evidence.basis, Basis::Metered)
                    && methods["shared"].as_f64().is_some_and(|v| v > 0.)
                {
                    blocked = Some("shared_energy_requires_allocation");
                }
                let config: Vec<_> = row
                    .deployment
                    .iter()
                    .map(|c| {
                        (
                            &c["name"],
                            &c["hardware"],
                            &c["runtime"],
                            &c["region"],
                            &c["os"],
                            &c["deployment"],
                        )
                    })
                    .collect();
                if configurations[side].get_or_insert_with(|| config.clone()) != &config {
                    blocked = Some("mixed_deployment_configurations");
                }
                found.push(row);
            }
            if !found.iter().all(|r| r.meets_requirements) {
                excluded.push(pair);
                blocked = Some("failed_equivalence_or_service_limits");
                continue;
            }
            differences.push(found[0].joules_per_success - found[1].joules_per_success);
            for row in found {
                error_sum = error_sum
                    .zip(row.energy_error_j_per_success)
                    .map(|(a, b)| a + b);
            }
        }
        let bound = error_sum
            .filter(|_| !differences.is_empty())
            .map(|e| e / differences.len() as f64);
        let result = savings::summarize(&differences, Some(&self.evidence), bound, blocked)?;
        Ok(json!({"name":self.name,"excluded_pairs":excluded,"savings_j_per_success":result}))
    }
}
