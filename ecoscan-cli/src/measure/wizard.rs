use super::*;
use std::io::{self, BufRead};
use std::str::FromStr;

pub(super) fn read<T: FromStr>(label: &str) -> Result<T> {
    loop {
        eprint!("{label} > ");
        io::stderr().flush()?;
        let mut s = String::new();
        ensure!(
            io::stdin().lock().read_line(&mut s)? > 0,
            "Missing answer to {label}. For CI supply --input FILE"
        );
        if !s.trim().is_empty() {
            if let Ok(v) = s.trim().parse() {
                return Ok(v);
            }
        }
        eprintln!("Required value missing or invalid. Try again.");
    }
}
pub(super) fn yes(label: &str) -> Result<bool> {
    loop {
        match read::<String>(label)?.to_lowercase().as_str() {
            "y" | "yes" => return Ok(true),
            "n" | "no" => return Ok(false),
            _ => eprintln!("Enter yes or no."),
        }
    }
}
fn pue() -> Result<f64> {
    read("Facility PUE for this IT energy (>=1)")
}
fn energy() -> Result<Energy> {
    loop {
        return Ok(
            match read::<String>(
                "Energy method [facility / it / meter / power / linear / shared / network / bandwidth / kepler / codecarbon]",
            )?
            .as_str()
            {
                "facility" => Energy::Facility {
                    kwh: read("Allocated facility kWh including overhead for all replicas")?,
                },
                "it" => Energy::It {
                    kwh: read("Allocated IT kWh for all replicas")?,
                    pue: pue()?,
                },
                "meter" => Energy::Meter {
                    start_kwh: read("Cumulative fleet meter at interval start (kWh)")?,
                    end_kwh: read("Cumulative fleet meter at interval end (kWh)")?,
                    pue: read("PUE (enter 1 if overhead already included)")?,
                },
                "power" => Energy::Power {
                    watts: read(
                        "Average IT watts per replica including idle, RAM, GPU and disk in scope",
                    )?,
                    pue: pue()?,
                },
                "linear" => Energy::Linear {
                    idle_w: read("Calibrated idle IT watts per replica")?,
                    peak_w: read("Calibrated peak IT watts per replica")?,
                    load_pct: read("Mean load % for this curve")?,
                    pue: pue()?,
                },
                "shared"=>Energy::Shared{
                    host_it_kwh:read("Whole host IT kWh")?,
                    idle_it_kwh:read("Idle portion of host IT kWh")?,
                    reserved_share:read("Workload share of reservations (0 to 1)")?,
                    usage_share:read("Workload share of active usage (0 to 1)")?,
                    pue:pue()?,
                },
                "bandwidth"=>Energy::Bandwidth{
                    mean_mbps:read("Actual mean Mbps over the interval including quiet periods, both directions")?,
                    kwh_per_gb:read("Network-only kWh per decimal GB")?,
                },
                "network" => Energy::Network {
                    ingress_gb: read("Total ingress GB")?,
                    egress_gb: read("Total egress GB")?,
                    kwh_per_gb: read("Network-only kWh per GB excluding compute and clients")?,
                },
                "kepler" => Energy::Kepler {
                    file: read("Kepler Prometheus range JSON file")?,
                    distinct_by:if yes("Multiple disjoint series of the same metric and zone? [yes/no]")?{
                        Some(read("Unique resource label, e.g. container_id")?)
                    }else{None},
                    max_gap_seconds: read("Maximum allowed sample gap in seconds")?,
                    pue: pue()?,
                },
                "codecarbon" => Energy::Codecarbon {
                    file: read("CodeCarbon CSV")?,
                    run_id: read("Run ID")?,
                    run_start: read("Actual run start RFC3339 with offset")?,
                    applied_pue: read("PUE already used by CodeCarbon")?,
                },
                _ => {
                    eprintln!("Choose a listed method");
                    continue;
                }
            },
        );
    }
}
fn optional<T: FromStr>(label: &str) -> Result<Option<T>> {
    loop {
        let value = read::<String>(&format!("{label} (or unknown)"))?;
        if value == "unknown" {
            return Ok(None);
        }
        if let Ok(number) = value.parse() {
            return Ok(Some(number));
        }
        eprintln!("Supply a number or unknown.");
    }
}

fn activity(replicas: u32) -> Result<activity::Activity> {
    let evidence =
        read("Evidence for observed replica counts, idle time, host power and any allocation")?;
    let idle_replicas = read("Replicas doing no useful work for this entire interval")?;
    let idle_facility_kwh = if idle_replicas > 0 && idle_replicas < replicas {
        optional("Facility kWh attributable to those idle replicas")?
    } else {
        None
    };
    let desired = optional("Desired replicas observed in this interval")?;
    let ready = optional("Ready replicas")?;
    let powered_hosts = optional("Physical hosts powered on in the same pool")?;
    let alternative = if yes(
        "Have an alternative for the same interval and electricity mix? [yes/no]",
    )? {
        Some(activity::Alternative {
            evidence: read("Alternative source, capacity, transition costs, availability and latency evidence")?,
            facility_kwh: read("Alternative facility kWh over this interval including restart and shifted work")?,
            same_work_and_service_constraints: yes("Same useful work, quality, latency, resilience and headroom requirements met? [yes/no]")?,
        })
    } else {
        None
    };
    Ok(activity::Activity {
        evidence,
        idle_replicas,
        idle_facility_kwh,
        desired,
        ready,
        powered_hosts,
        alternative,
    })
}

fn interval(start: Time, end: Time, track: bool, uncertainty: bool) -> Result<Interval> {
    eprintln!(
        "From {start} until at most {end}. Split at every change in supply, load, replica activity or powered host count."
    );
    let until = loop {
        let t = read("Interval end RFC3339 with offset")?;
        if t > start && t <= end {
            break t;
        }
        eprintln!("Enter a time after {start} and no later than {end}.");
    };
    let replicas =
        read("Allocated replicas or resource count for this interval (0 when released)")?;
    let energy_source =
        read("Energy evidence, meter coverage or power calibration and allocation method")?;
    let energy = if replicas == 0 {
        ensure!(
            yes("Confirm no electricity allocated in this released interval? [yes/no]")?,
            "Include any remaining allocated resources in the component count"
        );
        Energy::Facility { kwh: 0. }
    } else {
        energy()?
    };
    let energy_error_kwh = if uncertainty && replicas > 0 {
        optional("Absolute interval error in allocated kWh including overhead")?
    } else {
        None
    };
    let mut supplies = vec![];
    if replicas > 0 {
        loop {
            supplies.push(Supply {
                source: read(
                    "Physical electricity supply (local grid, on-site solar, coal, etc.)",
                )?,
                evidence: read(
                    "Factor source, zone, time, accounting basis and evidence for supply share",
                )?,
                percent: read("Share of consumed electricity %")?,
                g_per_kwh: read("Intensity g CO2e/kWh for this source and time")?,
                intensity_error_g_per_kwh: if uncertainty {
                    optional("Absolute supply intensity error in g CO2e/kWh")?
                } else {
                    None
                },
            });
            if !yes("Another supply in this interval? [yes/no]")? {
                break;
            }
        }
    }
    let embodied_source = read("Manufacturing data source and allocation evidence")?;
    let embodied = if yes("Allocate from a hardware lifecycle footprint? [yes/no]")? {
        Embodied::Hardware {
            host_kg: read("Manufacturing kg CO2e per host")?,
            lifetime_hours: read("Expected host lifetime in hours")?,
            share_per_replica: read("Reserved fraction per replica (0 to 1)")?,
        }
    } else {
        Embodied::Allocated {
            grams: read("Total allocated embodied g CO2e for this interval")?,
        }
    };
    Ok(Interval {
        end: until,
        replicas,
        energy_source,
        energy_error_kwh,
        energy,
        supplies,
        embodied_source,
        embodied,
        activity: if track {
            Some(activity(replicas)?)
        } else {
            None
        },
    })
}
pub(super) fn ask(operations: bool, uncertainty: bool) -> Result<Inventory> {
    eprintln!("Report a day, month or exact window. Use actual totals, no extrapolation. Include compute, network traffic, storage, clients and shared services once each.");
    let mut inv = Inventory {
        boundary: read("Application and system boundary")?,
        exclusions: read("Excluded components and reasons (or none)")?,
        start: read("Window start RFC3339 with offset")?,
        end: read("Window end RFC3339 with offset")?,
        unit: read("Functional unit (use requests for per-1000 reporting)")?,
        completed: read("Total completed units for this day, month or window across all tiers")?,
        count_source: read("Count source and workload definition")?,
        components: vec![],
    };
    ensure!(inv.start < inv.end, "Window end must follow start");
    loop {
        let mut c=Component{
            name:read("Unique component name, e.g. API, DB, GPU pool or network segment")?,
            hosting:read("Hosting (on-premises / cloud provider / edge)")?,
            deployment:read("Deployment (Docker, Kubernetes, VM, bare metal, managed service, etc.)")?,
            region:read("Deployment region and electricity zone")?,
            hardware:read("Instance, CPU vendor/model (Intel, AMD, ARM), cores, clock policy, RAM type/size/channels/speed, GPU, storage")?,
            os:read("OS and kernel")?, runtime:read("Language, runtime, framework, compiler flags, GC and worker settings")?,
            autoscaling:read("Autoscaling policy and capacity limits, or fixed")?,
            coverage:read("Resources, bandwidth, traffic and idle capacity covered. Add separate network intervals for additional GB-based energy")?,
            intervals:vec![]};
        let track = operations
            && yes("Record observed idle and scaling history for this component? [yes/no]")?;
        let mut start = inv.start;
        while start < inv.end {
            let slot = interval(start, inv.end, track, uncertainty)?;
            ensure!(
                slot.end > start && slot.end <= inv.end,
                "Interval outside reporting window"
            );
            start = slot.end;
            c.intervals.push(slot);
        }
        inv.components.push(c);
        if !yes("Another component or region to account for? [yes/no]")? {
            break;
        }
    }
    Ok(inv)
}
