# Workload efficiency, idle energy and scale-down

See [confidence and electricity reporting](CONFIDENCE.md) for meter inputs, empirical validation and 95% intervals for matched energy savings.

Use the [time-resolved inventory](MEASUREMENT.md) for absolute energy and emissions. Use the following three views to investigate why they differ. All inputs stay local to these commands. No command here deploys a workload, runs a load generator or contacts a cluster.

| Question | Command | Evidence |
|---|---|---|
| How do implementations compare at 10,000 requests/s? | `ecoscan workload` or `ecoscan workload --input study.json` | One inventory and matching traffic record for each run |
| What scale-down settings are declared? | `ecoscan capacity api.yaml scaling.yaml` | Supplied YAML, including rendered Helm output |
| Did capacity actually fall? How much idle energy might be avoidable? | `ecoscan measure --operations --save period.json` | Time-aligned operational observations and an optional alternative |

## Compare Java, Rust, Go and Python

Pereira et al. measured [specific implementations of benchmark programs](https://greenlab.di.uminho.pt/wp-content/uploads/2017/10/sleFinal.pdf). [Subsequent research](https://arxiv.org/abs/2410.05460) explains how implementation, active cores, execution time and memory use affect comparisons. Neither study establishes a conversion between Java and Rust for this API. A JVM service might sustain a given load with fewer replicas than another implementation and still use more electricity per success.

1. Define a successful business operation, including response correctness, durability and side effects. Fix endpoint mix, payload sizes, data distribution, concurrency policy, retries, caching, TLS, network, dependency behavior, success criteria and p99 limit. Record all of these in the protocol. Include failed work in energy. Count the successful top-level business request once.
2. Use the same hardware, OS, CPU and memory limits, region, power policy, meter domains and deployment strategy when isolating implementation differences. Record compiler flags, versions, worker counts, GC settings and warm-up. Include cold starts in a separate representative startup or autoscaling scenario. A comparison changing hardware or capacity measures the combined deployment change.
3. Choose a fixed measurement duration in whole seconds. Use the same arrival trace for each implementation. For 60 seconds at 10,000 scheduled requests/s, record 600,000 offered arrivals. Include generator drops, errors and timeouts in failures. Confirm the generator could sustain the rate and inspect short time buckets. A total alone cannot establish steady throughput. [Grafana's arrival-rate guide](https://grafana.com/blog/how-to-generate-a-constant-request-rate-in-grafana-k6-with-the-new-scenarios-api/) describes pacing. An iteration can issue multiple requests.
4. Create one `measure --save FILE` inventory per run. Set `unit` to `requests`, `completed` to the number of correct successes and record the exact window. Use matching boundary and exclusion descriptions. Keep energy from all allocated replicas, idle capacity, retries and support systems. Include energy consumed by work spilling past the window consistently or use a steady-state boundary. Keep load generators out of application meter totals unless explicitly in scope.
5. Run `ecoscan workload` to answer the questions. Alternatively supply a file like the following. The values are invented to illustrate the format. Replace the evidence, targets and paths with your own. Add a row per run, including repetitions. Relative inventory paths resolve from the study file, and telemetry paths resolve from each inventory. The output's `study` object can be saved separately for reuse.

```json
{
  "protocol": "Illustration. Same 60 s checkout trace after warm-up, same database snapshot and whole-rack allocation",
  "target_rps": 10000,
  "max_failure_percent": 0.1,
  "max_p99_ms": 150,
  "baseline": "java-1",
  "runs": [
    {
      "name":"java-1", "inventory":"java-1.json", "offered":600000,
      "evidence":"Gateway log and verifier A", "p99_ms":120, "equivalent_results":true,
      "counters":{
        "scope":"Dedicated API pool, summed over the same 60 seconds",
        "source":"Example PMU and controller readings",
        "cpu":{"cycles":360000000000,"instructions":540000000000,"busy_core_seconds":120},
        "memory":{"ram_type":"DDR5, 2 channels","read_bytes":60000000000,"write_bytes":30000000000,"peak_resident_bytes":4000000000}
      }
    },
    {
      "name":"rust-1", "inventory":"rust-1.json", "offered":600000,
      "evidence":"Gateway log and verifier B", "p99_ms":125, "equivalent_results":true
    }
  ]
}
```

For a run with E kWh, S successes, A scheduled requests and duration T seconds, Ecoscan reports the following.

| Metric | Calculation |
|---|---|
| Successful throughput | S / T |
| Failure percentage | 100 × (A − S) / A |
| Joules per success | 3,600,000 × E / S |
| Ratio to baseline | Run joules per success / baseline joules per success |
| SCI per 1,000 | 1,000 × (operational grams + allocated manufacturing grams) / S |

A ratio of 1.2 means 20% more energy per success for that run. Both runs must meet the declared latency, correctness and failure requirements. Use zero permitted failures to require exactly 10,000 successes/s on average. The CLI rejects inconsistent counts, duration or boundary labels and requires positive energy and successes for a comparison. It cannot verify the operator's evidence, equivalent service behavior, load trace, meter calibration or isolation. SCI can also vary with power supply or embodied allocation. Hold those constant to isolate energy effects.

Repeat paired runs in alternating order at several loads, including off-peak and saturation. Keep every run and its service-level outcome. Report dispersion, meter accuracy, allocation uncertainty and any excluded runs with reasons. Declare independent baseline and candidate run pairs in `comparisons` for a 95% interval on mean energy savings. Compare configurations at the highest **observed** sustainable rate meeting the same requirements. Avoid extrapolating from a single replica or assuming linear scaling. [SPECpower's methodology](https://www.spec.org/power_ssj2008/docs/SPECpower-Methodology.pdf) informs the use of multiple load points and active idle. [Green Metrics Tool](https://github.com/green-coding-solutions/green-metrics-tool) is a useful open-source reference for reproducible container scenarios.

### CPU and memory

Use deltas over the same window for the same devices and allocation. Record processor family, actual active cores, SMT, clock and turbo policy, thermal throttling, NUMA, memory type, population, channels, speed, capacity and bandwidth. The optional CPU and memory blocks are independent.

| Diagnostic | Calculation or interpretation |
|---|---|
| Cycles per success and IPC | Unhalted cycles / S and retired instructions / unhalted cycles |
| Busy time | Core-seconds × 1,000 / S in ms per success. Core-seconds / T gives mean busy cores |
| Effective GHz | Unhalted cycles / corresponding busy core-seconds / 10⁹. Match thread and core scopes and exclude reference cycles |
| DRAM traffic | Controller read plus write bytes divided by S, or by T × 10⁹ for decimal GB/s |
| Peak resident memory | Observed peak in bytes. This differs from installed capacity and DRAM traffic |

[Linux powercap](https://docs.kernel.org/power/powercap.html) and [Intel PCM](https://github.com/intel/pcm) describe relevant energy and performance counters. Check counter wraps, multiplexing, virtualization and domain overlap. [DRAM characterization research](https://arxiv.org/abs/1807.05102) demonstrates variation between devices. The CLI uses no universal joules per cycle or watts per GB by RAM generation. Prefer a whole-system meter. If separate non-overlapping CPU, DRAM, NIC, GPU or storage energy is available, enter each once in the inventory as allocated IT kWh. Network transfer and DRAM traffic are different quantities.

## Inspect deployment policy

From the repository root the relevant files are `deploy/kubernetes/api.yaml`, `deploy/kubernetes/dashboard.yaml`, `deploy/kubernetes/scaling.yaml` and `compose.yaml`. Pass these together to `ecoscan capacity`.

| Repository evidence | Interpretation |
|---|---|
| [API](../deploy/kubernetes/api.yaml) and [HPA](../deploy/kubernetes/scaling.yaml) | CPU request 250m per API container, HPA target 70% of requests, 2–3 pods, 300-second downscale stabilization. This policy alone cannot reach one or zero. The window is a recommendation history, with no guarantee of a reduction at 300 seconds. |
| [Frontend](../deploy/kubernetes/dashboard.yaml) | Two replicas with no matching autoscaler in the supplied base. Both frontend and API have disruption budgets. Review resilience and rollout requirements before reducing floors. |
| [Local Compose](../compose.yaml) | All four services set `container_name`, which [prevents Compose from scaling each above one](https://docs.docker.com/reference/compose-file/services/). A one-shot migration container is distinct from a continuously running service. |
| Helm and nodes | No Helm chart or node autoscaling configuration identified in this checkout. Deployed overlays and external controllers remain unknown. |

The inspector groups supplied Deployments, ReplicaSets, StatefulSets, HPAs and KEDA ScaledObjects by namespace, kind and name. Use one environment per invocation. Omitted namespaces match only other omissions. Review explicit bounds, disabled downscale policies, cooldowns and any status snapshots. Null fields mean unavailable or unspecified. Multiple declarations need review, especially when KEDA manages an HPA. Generic Helm values are hints. Supply [rendered templates](https://docs.helm.sh/docs/helm/helm_template/) with the effective values and namespace, or exported release resources. Supply resolved Compose configuration where overrides apply. The CLI does not execute templates, merge overlays, interpret arbitrary custom controllers or evaluate every HPA metric.

The static rule `AWS-SUS02-K8S` checks for a target in the same file. A separate manifest may supply it. CPU architecture is independent of autoscaling. Review [Kubernetes HPA behavior](https://kubernetes.io/docs/concepts/workloads/autoscaling/horizontal-pod-autoscale/), [KEDA scale settings](https://keda.sh/docs/latest/reference/scaledobject-spec/) and [node consolidation](https://kubernetes.io/docs/concepts/cluster-administration/node-autoscaling/) separately.

## Separate idle energy from avoidable energy

Use `measure --operations` for the additional questions. The [quiet-period inventory](examples/quiet.json) shows the optional `activity` object. Once enabled for a component, provide it in every interval. Split whenever observed counts, useful work, power allocation or electricity supply change. Use actual allocated counts in `replicas`. Record the source and definition of idle. Include queued work, maintenance, background processing, safety reserves and startup time. Low CPU alone cannot establish idleness.

- Obtain desired, actual and ready counts from workload/controller history such as [kube-state-metrics](https://github.com/kubernetes/kube-state-metrics). Correlate with request rate, latency, queue depth, resource requests, saturation, scaling events, failed metric lookups and controller conditions. A persistent desired count below actual warrants investigation. Rollout surge, termination time, minimums and stabilization can explain delays.
- Record `powered_hosts` only with matching physical power evidence. A terminated cloud instance, fewer nodes or fewer pods alone cannot establish that a physical host switched off. Keep remaining idle reservations in the inventory. Use a separate host component or allocated pool meter when pods disappear but host energy continues.
- Idle replica-hours equal the sum of idle counts times interval hours. If every replica was idle, all component energy in the interval is idle energy. For a partially idle pool supply attributed `idle_facility_kwh` or leave it unknown. Known subtotals exclude unknown splits. The report gives uncovered idle replica-hours, desired observation hours and comparable host boundaries. Zero decreases with zero comparable boundaries provides no evidence of unchanged host counts.
- Enter an `alternative` only for the same boundary, work, time and physical supply mix. Use an evidenced alternative that includes remaining host draw, shifted work, wake-up and recovery costs. Keep availability, headroom, redundancy and latency requirements. Ineligible alternatives produce no delta. If the scenario shifts demand across hours or zones, calculate two complete inventories instead.

```text
Signed energy difference = Σ eligible intervals (actual facility kWh − alternative facility kWh)
Signed operating grams   = Σ eligible intervals (interval difference × interval supply intensity)
```

Positive values represent potential reductions under the stated alternative. Negative values represent regressions. Only covered hours contribute. These comparisons never subtract from the reported inventory, change Eco-Score, or imply avoided manufacturing. [Energy-proportional computing research](https://research.google/pubs/the-case-for-energy-proportional-computing/) explains why active servers still draw power at low utilization.

In the invented quiet-period example, three idle pods fall to two while two hosts stay powered. Five idle replica-hours account for 0.46 kWh. The second hour alone has an eligible alternative of 0.18 kWh versus 0.22 kWh, a potential 0.04 kWh or 20 g CO₂e reduction at the example intensity. The first hour has no comparison. Zero completions leave SCI undefined even though the pool consumed electricity.
