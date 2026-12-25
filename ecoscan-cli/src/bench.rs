//! Runtime micro-benchmarking and energy/carbon estimation for `ecoscan bench`.
//!
//! Executes arbitrary commands across warmup and measured iterations, collects OS resource
//! usage (`real`/`user`/`sys` time and peak RSS where supported via `/usr/bin/time`),
//! computes DVFS + memory energy & CO2eq using `crate::carbon::DeploymentProfile`, and
//! optionally persists results to SQLite (`benchmark_runs`) for regression comparisons.

use crate::cache::sha256_hex;
use crate::carbon::{cpu_watts_at, DeploymentProfile, CCF_RAM_WATTS_PER_GB};
use crate::storage::{BenchmarkRunRecord, HistoryStore};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct BenchOptions {
    pub command: Vec<String>,
    pub iterations: usize,
    pub warmup: usize,
    pub profile: DeploymentProfile,
    pub save_history: bool,
    pub compare_last: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchComparison {
    pub previous_commit: Option<String>,
    pub previous_id: i64,
    pub previous_executed_at: String,
    pub previous_wall_ms_mean: f64,
    pub previous_peak_rss_kb: u64,
    pub previous_est_energy_mwh: f64,
    pub previous_est_co2_mg: f64,
    pub wall_delta_pct: f64,
    pub rss_delta_pct: f64,
    pub energy_delta_pct: f64,
    pub co2_delta_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchReport {
    pub git_commit: Option<String>,
    pub command_line: String,
    pub command_hash: String,
    pub working_dir: String,
    pub iterations: usize,
    pub warmup_runs: usize,
    pub exit_code: i32,
    pub wall_ms_mean: f64,
    pub wall_ms_min: f64,
    pub wall_ms_max: f64,
    pub cpu_time_ms_mean: f64,
    pub avg_cpu_percent: f64,
    pub peak_rss_kb: u64,
    pub active_power_watts: f64,
    pub est_energy_mwh: f64,
    pub est_energy_joules: f64,
    pub est_co2_mg: f64,
    pub cloud_profile: String,
    pub grid_intensity_g_kwh: f64,
    pub rusage_measured: bool,
    pub stored_run_id: Option<i64>,
    pub previous: Option<BenchComparison>,
}

#[derive(Debug, Clone, Copy)]
struct SingleSample {
    exit_code: i32,
    wall_ms: f64,
    cpu_time_ms: Option<f64>,
    peak_rss_kb: Option<u64>,
}

/// Runs warmup and timed iterations of `opts.command`, computes energy & CO2, and optionally persists to SQLite.
pub fn run_benchmark(opts: &BenchOptions, db_path: &Path) -> Result<BenchReport> {
    if opts.command.is_empty() {
        bail!("Missing command to benchmark. Usage: ecoscan bench [OPTIONS] -- <CMD> [ARGS...]");
    }
    let iterations = opts.iterations.max(1);
    let prog = &opts.command[0];
    let args = &opts.command[1..];
    let command_line = format_command_line(&opts.command);
    let command_hash = sha256_hex(command_line.as_bytes());
    let working_dir = std::env::current_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| ".".to_string());

    let git_commit = Command::new("git")
        .args(["rev-parse", "--verify", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
    run_warmup_batch(prog, args, opts.warmup)?;

    let samples = run_measured_batch(prog, args, iterations)?;
    let stats = aggregate_samples(&samples, &opts.profile);

    let (executed_at, executed_at_unix) = utc_now_iso_and_unix();
    let record = BenchmarkRunRecord {
        git_commit: git_commit.clone(),
        id: 0,
        command_line: command_line.clone(),
        command_hash: command_hash.clone(),
        working_dir: working_dir.clone(),
        executed_at,
        executed_at_unix,
        iterations,
        warmup_runs: opts.warmup,
        exit_code: stats.exit_code,
        wall_ms_mean: stats.wall_ms_mean,
        wall_ms_min: stats.wall_ms_min,
        wall_ms_max: stats.wall_ms_max,
        cpu_time_ms_mean: stats.cpu_time_ms_mean,
        avg_cpu_percent: stats.avg_cpu_percent,
        peak_rss_kb: stats.peak_rss_kb,
        est_energy_mwh: stats.est_energy_mwh,
        est_co2_mg: stats.est_co2_mg,
        cloud_profile: opts.profile.profile_name.clone(),
        grid_intensity: opts.profile.carbon_intensity_g_kwh,
    };

    let (stored_run_id, previous) = persist_and_compare(opts, db_path, &record);

    Ok(BenchReport {
        git_commit,
        command_line,
        command_hash,
        working_dir,
        iterations,
        warmup_runs: opts.warmup,
        exit_code: stats.exit_code,
        wall_ms_mean: stats.wall_ms_mean,
        wall_ms_min: stats.wall_ms_min,
        wall_ms_max: stats.wall_ms_max,
        cpu_time_ms_mean: stats.cpu_time_ms_mean,
        avg_cpu_percent: stats.avg_cpu_percent,
        peak_rss_kb: stats.peak_rss_kb,
        active_power_watts: stats.active_power_watts,
        est_energy_mwh: stats.est_energy_mwh,
        est_energy_joules: stats.est_energy_joules,
        est_co2_mg: stats.est_co2_mg,
        cloud_profile: opts.profile.profile_name.clone(),
        grid_intensity_g_kwh: opts.profile.carbon_intensity_g_kwh,
        rusage_measured: stats.rusage_measured,
        stored_run_id,
        previous,
    })
}

fn run_warmup_batch(prog: &str, args: &[String], warmup: usize) -> Result<()> {
    for _ in 0..warmup {
        let _ = invoke_child_direct(prog, args)?;
    }
    Ok(())
}

fn run_measured_batch(prog: &str, args: &[String], iterations: usize) -> Result<Vec<SingleSample>> {
    let mut out = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        out.push(measure_single_invocation(prog, args)?);
    }
    Ok(out)
}

fn persist_and_compare(
    opts: &BenchOptions,
    db_path: &Path,
    record: &BenchmarkRunRecord,
) -> (Option<i64>, Option<BenchComparison>) {
    let store_res = if opts.save_history || (opts.compare_last && db_path.exists()) {
        HistoryStore::open(db_path).ok()
    } else {
        None
    };

    let Some(mut store) = store_res else {
        return (None, None);
    };

    let prev_record = store
        .latest_benchmark_for_command(&record.command_hash)
        .ok()
        .flatten();
    let comparison = prev_record.map(|prev| BenchComparison {
        previous_id: prev.id,
        previous_commit: prev.git_commit,
        previous_executed_at: prev.executed_at,
        previous_wall_ms_mean: prev.wall_ms_mean,
        previous_peak_rss_kb: prev.peak_rss_kb,
        previous_est_energy_mwh: prev.est_energy_mwh,
        previous_est_co2_mg: prev.est_co2_mg,
        wall_delta_pct: pct_delta(record.wall_ms_mean, prev.wall_ms_mean),
        rss_delta_pct: pct_delta(record.peak_rss_kb as f64, prev.peak_rss_kb as f64),
        energy_delta_pct: pct_delta(record.est_energy_mwh, prev.est_energy_mwh),
        co2_delta_pct: pct_delta(record.est_co2_mg, prev.est_co2_mg),
    });

    let stored_id = if opts.save_history {
        store.record_benchmark_run(record).ok()
    } else {
        None
    };

    (stored_id, comparison)
}

fn measure_single_invocation(prog: &str, args: &[String]) -> Result<SingleSample> {
    // Probe the wrapper once, before running user code. A restricted macOS
    // sysctl can make time -l fail even when the child succeeded.
    static CAN_TIME: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        Path::new("/usr/bin/time").is_file()
            && (!cfg!(target_os = "macos")
                || Command::new("/usr/bin/time")
                    .args(["-l", "-p", "/usr/bin/true"])
                    .output()
                    .is_ok_and(|o| o.status.success()))
    });
    if *CAN_TIME {
        if cfg!(target_os = "macos") {
            if let Ok(sample) = invoke_macos_time(prog, args) {
                return Ok(sample);
            }
        } else if cfg!(target_os = "linux") {
            if let Ok(sample) = invoke_linux_time(prog, args) {
                return Ok(sample);
            }
        }
    }
    invoke_child_direct(prog, args)
}

fn invoke_macos_time(prog: &str, args: &[String]) -> Result<SingleSample> {
    let start = Instant::now();
    let out = Command::new("/usr/bin/time")
        .args(["-l", "-p", prog])
        .args(args)
        .output()
        .with_context(|| format!("Failed to spawn `/usr/bin/time` for `{prog}`"))?;
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    let stderr_str = String::from_utf8_lossy(&out.stderr);
    let (user_s, sys_s, rss_bytes) = parse_macos_time_stderr(&stderr_str);
    let cpu_time_ms = user_s.zip(sys_s).map(|(u, s)| (u + s) * 1000.0);
    let peak_rss_kb = rss_bytes.map(|b| b / 1024);

    if cpu_time_ms.is_none() && peak_rss_kb.is_none() {
        bail!("macOS /usr/bin/time trailer not found");
    }

    Ok(SingleSample {
        exit_code: out.status.code().unwrap_or(-1),
        wall_ms: elapsed_ms,
        cpu_time_ms,
        peak_rss_kb,
    })
}

fn invoke_linux_time(prog: &str, args: &[String]) -> Result<SingleSample> {
    let start = Instant::now();
    let out = Command::new("/usr/bin/time")
        .args(["-f", "ECOSCAN_RUSAGE user=%U sys=%S rss_kb=%M", prog])
        .args(args)
        .output()
        .with_context(|| format!("Failed to spawn `/usr/bin/time` for `{prog}`"))?;
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    let stderr_str = String::from_utf8_lossy(&out.stderr);
    let parsed = parse_linux_time_stderr(&stderr_str);
    let Some((user_s, sys_s, rss_kb)) = parsed else {
        bail!("Linux GNU time trailer not found");
    };
    Ok(SingleSample {
        exit_code: out.status.code().unwrap_or(-1),
        wall_ms: elapsed_ms,
        cpu_time_ms: Some((user_s + sys_s) * 1000.0),
        peak_rss_kb: Some(rss_kb),
    })
}

fn invoke_child_direct(prog: &str, args: &[String]) -> Result<SingleSample> {
    let start = Instant::now();
    let out = Command::new(prog)
        .args(args)
        .output()
        .with_context(|| format!("Failed to execute benchmark command `{prog}`"))?;
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    Ok(SingleSample {
        exit_code: out.status.code().unwrap_or(-1),
        wall_ms: elapsed_ms,
        cpu_time_ms: None,
        peak_rss_kb: None,
    })
}

/// Parses `user`, `sys`, and `maximum resident set size` (bytes) from macOS `/usr/bin/time -l -p`.
pub fn parse_macos_time_stderr(stderr: &str) -> (Option<f64>, Option<f64>, Option<u64>) {
    let mut user_s = None;
    let mut sys_s = None;
    let mut rss_bytes = None;

    for raw_line in stderr.lines().rev().take(28) {
        let line = raw_line.trim();
        if let Some(rest) = line.strip_prefix("user ") {
            if let Ok(v) = rest.trim().parse::<f64>() {
                user_s = Some(v);
            }
        } else if let Some(rest) = line.strip_prefix("sys ") {
            if let Ok(v) = rest.trim().parse::<f64>() {
                sys_s = Some(v);
            }
        } else if line.ends_with("maximum resident set size") {
            if let Some(num_str) = line.split_whitespace().next() {
                if let Ok(bytes) = num_str.parse::<u64>() {
                    rss_bytes = Some(bytes);
                }
            }
        }
    }
    (user_s, sys_s, rss_bytes)
}

/// Parses `ECOSCAN_RUSAGE user=... sys=... rss_kb=...` from Linux GNU time output.
pub fn parse_linux_time_stderr(stderr: &str) -> Option<(f64, f64, u64)> {
    let line = stderr
        .lines()
        .rev()
        .find(|l| l.contains("ECOSCAN_RUSAGE "))?;
    let mut user_s = None;
    let mut sys_s = None;
    let mut rss_kb = None;
    for tok in line.split_whitespace() {
        if let Some(v) = tok.strip_prefix("user=") {
            user_s = v.parse::<f64>().ok();
        } else if let Some(v) = tok.strip_prefix("sys=") {
            sys_s = v.parse::<f64>().ok();
        } else if let Some(v) = tok.strip_prefix("rss_kb=") {
            rss_kb = v.parse::<u64>().ok();
        }
    }
    Some((user_s?, sys_s?, rss_kb?))
}

struct AggregatedBench {
    exit_code: i32,
    wall_ms_mean: f64,
    wall_ms_min: f64,
    wall_ms_max: f64,
    cpu_time_ms_mean: f64,
    avg_cpu_percent: f64,
    peak_rss_kb: u64,
    active_power_watts: f64,
    est_energy_mwh: f64,
    est_energy_joules: f64,
    est_co2_mg: f64,
    rusage_measured: bool,
}

fn aggregate_samples(samples: &[SingleSample], profile: &DeploymentProfile) -> AggregatedBench {
    let n = samples.len().max(1) as f64;
    let mut wall_sum = 0.0;
    let mut wall_min = f64::INFINITY;
    let mut wall_max = 0.0f64;
    let mut cpu_sum = 0.0;
    let mut cpu_count = 0usize;
    let mut peak_rss_kb = 0u64;
    let mut exit_code = 0i32;

    for s in samples {
        wall_sum += s.wall_ms;
        wall_min = wall_min.min(s.wall_ms);
        wall_max = wall_max.max(s.wall_ms);
        if let Some(c) = s.cpu_time_ms {
            cpu_sum += c;
            cpu_count += 1;
        }
        if let Some(r) = s.peak_rss_kb {
            peak_rss_kb = peak_rss_kb.max(r);
        }
        if s.exit_code != 0 {
            exit_code = s.exit_code;
        }
    }

    let wall_ms_mean = wall_sum / n;
    let rusage_measured = cpu_count > 0 || peak_rss_kb > 0;
    let cpu_time_ms_mean = if cpu_count > 0 {
        cpu_sum / (cpu_count as f64)
    } else {
        wall_ms_mean
    };
    let avg_cpu_percent = if wall_ms_mean > 0.0 {
        ((cpu_time_ms_mean / wall_ms_mean) * 100.0).clamp(0.5, 400.0)
    } else {
        100.0
    };

    let mem_gb = (peak_rss_kb as f64) / (1024.0 * 1024.0);
    let ram_watts = if mem_gb > 0.0 {
        mem_gb * CCF_RAM_WATTS_PER_GB
    } else {
        profile.ram_gb.max(0.0) * CCF_RAM_WATTS_PER_GB * 0.25
    };
    let cpu_watts = cpu_watts_at(profile, avg_cpu_percent.min(100.0), profile.freq_ratio);
    let active_power_watts = (cpu_watts + ram_watts) * profile.pue;
    let duration_secs = wall_ms_mean / 1000.0;
    let energy_wh = active_power_watts * (duration_secs / 3600.0);
    let est_energy_mwh = energy_wh * 1000.0;
    let est_energy_joules = active_power_watts * duration_secs;
    // 1 Wh * (gCO2eq / kWh) = mgCO2eq
    let est_co2_mg = energy_wh * profile.carbon_intensity_g_kwh;

    AggregatedBench {
        exit_code,
        wall_ms_mean: round3(wall_ms_mean),
        wall_ms_min: round3(if wall_min.is_finite() { wall_min } else { 0.0 }),
        wall_ms_max: round3(wall_max),
        cpu_time_ms_mean: round3(cpu_time_ms_mean),
        avg_cpu_percent: round3(avg_cpu_percent),
        peak_rss_kb,
        active_power_watts: round3(active_power_watts),
        est_energy_mwh: round6(est_energy_mwh),
        est_energy_joules: round6(est_energy_joules),
        est_co2_mg: round6(est_co2_mg),
        rusage_measured,
    }
}

fn format_command_line(parts: &[String]) -> String {
    parts
        .iter()
        .map(|part| {
            if part.contains(char::is_whitespace) || part.is_empty() {
                format!("{part:?}")
            } else {
                part.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn pct_delta(curr: f64, prev: f64) -> f64 {
    if prev.abs() < f64::EPSILON {
        0.0
    } else {
        (((curr - prev) / prev) * 1000.0).round() / 10.0
    }
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn round6(v: f64) -> f64 {
    (v * 1_000_000.0).round() / 1_000_000.0
}

fn utc_now_iso_and_unix() -> (String, i64) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let iso = format_unix_iso(secs);
    (iso, secs)
}

fn format_unix_iso(unix_secs: i64) -> String {
    let days_since_epoch = unix_secs.div_euclid(86_400);
    let secs_of_day = unix_secs.rem_euclid(86_400);
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;
    let (year, month, day) = civil_from_days(days_since_epoch);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let yr = y + i64::from(m <= 2);
    (yr, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn parses_macos_and_linux_time_outputs() {
        let mac_err = "real 0.04\nuser 0.02\nsys 0.01\n  4194304  maximum resident set size\n";
        let (u, s, rss) = parse_macos_time_stderr(mac_err);
        assert_eq!(u, Some(0.02));
        assert_eq!(s, Some(0.01));
        assert_eq!(rss, Some(4_194_304));

        let lin_err = "hello\nECOSCAN_RUSAGE user=0.12 sys=0.03 rss_kb=8192\n";
        assert_eq!(parse_linux_time_stderr(lin_err), Some((0.12, 0.03, 8192)));
    }

    #[test]
    fn benchmark_executes_persists_and_compares_last_run() {
        let dir = TempDir::new().unwrap();
        let db = dir.path().join("bench.db");
        let opts = BenchOptions {
            command: vec![
                std::env::current_exe().unwrap().display().to_string(),
                "--list".into(),
            ],
            iterations: 2,
            warmup: 1,
            profile: DeploymentProfile::from_preset("onprem").unwrap(),
            save_history: true,
            compare_last: true,
        };
        let first = run_benchmark(&opts, &db).unwrap();
        assert_eq!(first.exit_code, 0);
        assert!(first.stored_run_id.is_some());
        assert!(first.previous.is_none());
        assert!(first.est_energy_mwh >= 0.0);

        let second = run_benchmark(&opts, &db).unwrap();
        assert!(second.previous.is_some());
        assert_eq!(
            second.previous.as_ref().unwrap().previous_id,
            first.stored_run_id.unwrap()
        );
    }
}
