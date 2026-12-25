//! Read each telemetry export once. Require aligned samples rather than prorating across supply changes.
use super::*;
use std::collections::{BTreeMap, HashMap};

#[derive(Deserialize)]
struct Response {
    status: String,
    data: Matrix,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Matrix {
    result_type: String,
    result: Vec<Series>,
}
#[derive(Deserialize)]
struct Series {
    metric: BTreeMap<String, String>,
    values: Vec<(f64, String)>,
}

struct Trace {
    // Joules consumed since the first point and duration of the preceding gap.
    points: BTreeMap<i64, (f64, i64)>,
}
fn millis(t: Time) -> Result<i64> {
    ensure!(
        t.timestamp_subsec_nanos().is_multiple_of(1_000_000),
        "Use millisecond-aligned timestamps for telemetry"
    );
    Ok(t.timestamp_millis())
}
impl Trace {
    fn read(path: &Path, distinct_by: Option<&str>) -> Result<Vec<Self>> {
        let response: Response =
            serde_json::from_reader(std::io::BufReader::new(fs::File::open(path)?))?;
        ensure!(
            response.status == "success" && response.data.result_type == "matrix",
            "Expected Prometheus range query matrix"
        );
        let series = response.data.result;
        let first = series.first().context("No Kepler series")?;
        ensure!(
            series.len() == 1 || distinct_by.is_some(),
            "Specify distinct_by for multiple disjoint series"
        );
        let mut ids = HashSet::new();
        for row in &series {
            for key in ["__name__", "zone"] {
                ensure!(
                    row.metric.get(key) == first.metric.get(key),
                    "Kepler metric or zone mismatch"
                );
            }
            if let Some(key) = distinct_by {
                let id = row.metric.get(key).context("Missing distinct_by label")?;
                ensure!(
                    !id.trim().is_empty() && ids.insert(id),
                    "Duplicate or empty Kepler resource ID"
                );
            }
        }
        series.into_iter().map(Self::from_series).collect()
    }
    fn from_series(series: Series) -> Result<Self> {
        let name = series
            .metric
            .get("__name__")
            .context("Missing Kepler metric name")?;
        let counter = name.ends_with("_joules_total");
        ensure!(
            name.starts_with("kepler_") && (counter || name.ends_with("_watts")),
            "Expected Kepler joule counter or watt gauge"
        );
        let mut points = BTreeMap::new();
        let mut previous = None;
        let mut joules = 0.;
        for (ts, value) in series.values {
            let ms = ts * 1000.;
            ensure!(
                ms.is_finite() && ms.abs() < 9e15 && (ms - ms.round()).abs() < 0.001,
                "Invalid Prometheus timestamp"
            );
            let t = ms.round() as i64;
            let value = quantity(value.parse()?)?;
            let gap = if let Some((prior, v)) = previous {
                ensure!(t > prior, "Non-increasing timestamps");
                let gap = t - prior;
                joules += if counter {
                    ensure!(
                        value >= v,
                        "Counter reset. Split the series at a verified reset boundary"
                    );
                    value - v
                } else {
                    (value + v) * 0.5 * (gap as f64 / 1000.)
                };
                gap
            } else {
                0
            };
            previous = Some((t, value));
            points.insert(t, (quantity(joules)?, gap));
        }
        Ok(Self { points })
    }
}

#[derive(Deserialize)]
struct RunRow {
    run_id: String,
    duration: f64,
    energy_consumed: f64,
    pue: Option<f64>,
}
type Runs = HashMap<String, BTreeMap<i64, (f64, Option<f64>)>>;
fn runs(path: &Path) -> Result<Runs> {
    let mut runs = Runs::new();
    // ecoscan-ignore GCI99: CodeCarbon exports CSV. Stream its rows without converting formats.
    for row in csv::Reader::from_path(path)?.deserialize() {
        let row: RunRow = row?;
        present(&[&row.run_id])?;
        let ms = quantity(row.duration)? * 1000.;
        ensure!(ms < 9e15, "Invalid run duration");
        let series = runs.entry(row.run_id).or_default();
        if let Some((last, (kwh, _))) = series.last_key_value() {
            ensure!(
                ms.round() as i64 > *last && row.energy_consumed >= *kwh,
                "Non-increasing duration or decreasing CodeCarbon total"
            );
        }
        series.insert(ms.round() as i64, (quantity(row.energy_consumed)?, row.pue));
    }
    Ok(runs)
}

pub(super) struct Sources<'a> {
    dir: &'a Path,
    traces: HashMap<PathBuf, (Option<String>, Vec<Trace>)>,
    origins: HashMap<(PathBuf, String), (Time, f64)>,
    runs: HashMap<PathBuf, Runs>,
    last_end: HashMap<(PathBuf, String), Time>,
}
impl<'a> Sources<'a> {
    pub fn new(dir: &'a Path) -> Self {
        Self {
            dir,
            traces: HashMap::new(),
            origins: HashMap::new(),
            runs: HashMap::new(),
            last_end: HashMap::new(),
        }
    }
    fn register(&mut self, file: &Path, run: &str, start: Time, end: Time) -> Result<PathBuf> {
        let path = self
            .dir
            .join(file)
            .canonicalize()
            .with_context(|| format!("Reading {}", file.display()))?;
        let key = (path.clone(), run.to_owned());
        if let Some(prev) = self.last_end.insert(key, end) {
            ensure!(
                prev <= start,
                "Overlapping reuse of the same telemetry export"
            );
        }
        Ok(path)
    }
    pub fn kepler(
        &mut self,
        file: &Path,
        start: Time,
        end: Time,
        max_gap: u32,
        distinct_by: Option<&str>,
    ) -> Result<f64> {
        let path = self.register(file, "", start, end)?;
        if !self.traces.contains_key(&path) {
            self.traces.insert(
                path.clone(),
                (
                    distinct_by.map(str::to_owned),
                    Trace::read(&path, distinct_by)?,
                ),
            );
        }
        let (key, traces) = &self.traces[&path];
        ensure!(
            key.as_deref() == distinct_by,
            "Multiple grouping keys for one export"
        );
        // Accumulate the original unit before conversion. Repeated kWh rounding can
        // move an otherwise exact fleet total across an SCI threshold.
        let mut joules = 0.;
        let (a, b) = (millis(start)?, millis(end)?);
        for series in traces {
            let trace = &series.points;
            let first = trace
                .get(&a)
                .context("Missing Kepler interval start reading")?
                .0;
            let last = trace
                .get(&b)
                .context("Missing Kepler interval end reading")?
                .0;
            ensure!(
                trace
                    .range((a + 1)..=b)
                    .all(|(_, (_, gap))| *gap <= i64::from(max_gap) * 1000),
                "Kepler gap exceeds configured limit"
            );
            joules += last - first;
        }
        Ok(joules / 3_600_000.)
    }
    pub fn codecarbon(
        &mut self,
        file: &Path,
        run: &str,
        origin: Time,
        start: Time,
        end: Time,
        pue: f64,
    ) -> Result<f64> {
        present(&[run])?;
        let path = self.register(file, run, start, end)?;
        if let Some(previous) = self
            .origins
            .insert((path.clone(), run.to_owned()), (origin, pue))
        {
            ensure!(
                previous == (origin, pue),
                "Conflicting origin or PUE for one CodeCarbon run"
            );
        }
        if !self.runs.contains_key(&path) {
            self.runs.insert(path.clone(), runs(&path)?);
        }
        let series = self.runs[&path]
            .get(run)
            .context("Unknown CodeCarbon run_id")?;
        let (a, b) = (
            millis(start)? - millis(origin)?,
            millis(end)? - millis(origin)?,
        );
        ensure!(a >= 0, "CodeCarbon run starts after the requested interval");
        let first = if a == 0 {
            0.
        } else {
            series
                .get(&a)
                .context("Missing CodeCarbon cumulative reading at interval start")?
                .0
        };
        let last = series
            .get(&b)
            .context("CodeCarbon duration does not match interval end")?
            .0;
        ensure!(
            series
                .range(a..=b)
                .all(|(_, (_, v))| v.is_none_or(|value| value == pue)),
            "PUE differs from CodeCarbon CSV"
        );
        // energy_consumed is already PUE-scaled.
        Ok(last - first)
    }
}
