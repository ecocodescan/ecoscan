# Ecoscan CLI sustainability gap analysis

Reviewed 20 December 2026 against CLI 0.0.1, source revision `34ce84b`. Scope includes code inspection, local experiments, automated tests and selected primary-source checks. No production infrastructure, meter readings, cloud invoices or representative traffic were supplied. This review does not certify conformance or validate every rule.

**Use Ecoscan to prioritize code review and explore deployment scenarios.** A repository scan cannot establish how much electricity the deployed system consumed or how much a fix saved. For an accountable SCI result, supply independently substantiated quantities for one boundary and period to `sci`. Keep the evidence with the result.

## Implementation update

Use the [measurement guide](MEASUREMENT.md) for inventory accounting and the [workload guide](WORKLOAD.md) for a repository-specific deployment review. The latest workload, idle and capacity changes are source-only and untested. The original review below records the pre-change state at `34ce84b`. Its old outputs and reproduction commands apply only to that revision.

| Finding | Current behavior | Remaining evidence needed |
|---|---|---|
| Language, CPU and memory | Compare per-success energy at matched offered load, check latency and failures, derive CPU and memory diagnostics. Retired the annual finding-weighted language multiplier. | Controlled implementation runs, counters, meter boundaries and reproducibility evidence. |
| Idle capacity | Count observed idle replica-hours and separate pod and host changes. Only signed comparisons with an eligible alternative quantify potential savings. | Controller history, host power evidence, full transition costs and service constraints. |
| Scaling policy | Join supplied HPA and KEDA targets across rendered manifests. Identify fixed Compose names. | Effective release settings, metrics health, downscale history, placement and node consolidation. |
| Implicit deployment | Static scans omit carbon by default. Select an annual scenario or enter a time-resolved inventory. | Confirm the real system boundary, components, completed units and omissions. |
| Traffic, load, region and supply | Split by time, grid, replica count and hardware. Allocate shared idle and active energy separately, support traffic totals or measured Mbps. | Actual meters, network-only factors and allocation evidence. |
| Telemetry | Timed Kepler counter deltas and watt integration, per-run cumulative CodeCarbon CSV, no duplicate PUE. Snapshot imports no longer extrapolate yearly energy or infer CPU load. | Independent rack-meter validation and full coverage of disjoint domains. |
| Annual model | Reject unknown profiles and incompatible VM types. One formula for annual scenarios, 0.059 kWh/GB network transport only, no language-based or finding-based hardware reductions. Preserve snapshots. | Built-in values remain illustrative. Do not use preset factors as time-specific observations. |
| Detectors | Comments no longer conceal missing JS compression. Asset pruning is labeled as a legacy ID. | Broader paired tests, accuracy studies and measured savings by rule. |

Annual US East fixture output changed from 214.16 operating kWh and 131.11 kg to 133.13 operating kWh and 70.97 kg. This is a change in the calculation boundary and rounding, **not a physical reduction**. Compare only results with the same scope and methodology. The API protocol version alone does not distinguish annual revisions.

## Original review at 34ce84b

### Which inputs mattered?

| Factor | Effect on annual energy, CO₂e and SCI | Effect on Eco-Score |
|---|---|---|
| Code volume, rules, exclusions | Findings affect hypothetical savings. With fixed deployment inputs, the baseline is independent of code size and findings. | File and line counts normalize penalties. Rule selection, coverage, suppressions and remediation estimates matter. |
| Requests or business volume | Monthly requests set the SCI denominator. No automatic change to power, instance count or bytes. Local `sci` accepts a user-defined unit, such as an order. | None |
| Data volume | Monthly GB affects energy and carbon separately from requests. No derivation from actual response sizes, traffic logs, storage or I/O. | Only indirect effects through source findings |
| Language, runtime, frameworks | `scan` and `estimate` display a language mix weighted by findings. Only `compare` uses a relative language multiplier to scale the candidate's compute and allocated hardware emissions. | Language determines applicable rules. No fixed penalty for a language. |
| Load and power | `estimate` accepts average CPU utilization, idle and peak watts, frequency ratio, RAM and PUE. `scan` uses the preset CPU load. No measured utilization, concurrency, burst profile or autoscaling. | None |
| On-premises, cloud and architecture | 11 named profiles including on-premises, 20 VM types including x86 and ARM. A selected VM supplies power, memory and allocation assumptions. No automatic inventory of replicas, databases, managed services, GPUs or multiple tiers. | Infrastructure code can trigger findings. Deployment selection has no direct effect. |
| OS and timing | No deployed OS, kernel or runtime-version correction. Annual model assumes 8,760 hours. `bench` observes command duration and, where available, OS CPU/RSS statistics. It estimates watts. | Neither OS nor runtime duration enters the formula. |
| Region and time of use | A profile, numeric override or JSON snapshot supplies one intensity. Region presets can also change PUE. No time series, scheduling, grid freshness checks or energy-weighted multi-region aggregation. | None |

See [command wiring](src/main.rs), [scan configuration](src/config.rs), [model and presets](src/carbon.rs), [benchmark](src/bench.rs) and [scoring](src/model.rs). Use `scan --carbon` to expand the terminal display. Regular nonempty scans already include the carbon model in JSON. The SCI gate tests the modeled baseline. The score gate tests static findings.

### What the original calculations meant

**Eco-Score** combines 70% severity density and 30% remediation effort after separate exponential transformations. Critical, major, minor and informational penalties are 10, 5, 2 and 0.5. See the [exact formula](ARCHITECTURE.md#3-mathematical--computation-formulas). These are Ecoscan choices. [ISO/IEC 25010](https://www.iso.org/standard/78176.html) describes a software product quality model. It provides no evidence that a given score corresponds to an emissions level.

**Annual scenario** uses the following relationships, omitting intermediate rounding. Here G is annual GB, I is g CO₂e/kWh, u is average fractional CPU load, f is the clamped frequency ratio and N is monthly requests.

```text
CPU watts       = idle + u × (peak − idle) × f^2.4
Compute kWh     = (CPU watts + 0.392 × RAM GB) × PUE × 8,760 / 1,000
Operational E   = compute kWh + 0.194 × G
Displayed total = compute kWh + 0.300 × G
Embodied M (g)  = 1,000 × host kg CO₂e × allocated share / lifetime years
                  + 0.106 × G × I
Annual kg CO₂e  = (E × I + M) / 1,000
SCI             = (E × I + M) / (12 × N / 1,000)  g CO₂e per 1,000 requests
```

Use `baseline_operational_kwh_year` for modeled operating electricity. The displayed total includes a manufacturing energy equivalent for transfer. Using that total in the SCI formula and adding all of M again would double count that term.

**Operator calculation** in [sci.rs](src/sci.rs) computes `(E × I + M) / R`. The [worked example](README.md#interpreting-measurements) returned 1.00 g CO₂e per 1,000 requests with bounds 0.96–1.04 for ±1 kWh. It checks quantities and source labels. It cannot verify meter quality, hardware allocation, coverage or grid matching. Local calculation requires an observation time. Recording requires a window start and whole requests. The interval reflects energy uncertainty alone.

### What changed in the original controlled runs?

The same nine bundled files produced 55 findings and 16.3/100 with the default rule selection. Each row below uses 50 GB/month and 1 million requests/month unless specified. These are outputs of the built-in model, rounded for display. The presets represent different hardware allocations, so the on-premises and AWS rows cannot establish migration savings.

| Scenario | Operating kWh/year | Displayed kWh/year | kg CO₂e/year | g CO₂e/1k requests | Eco-Score |
|---|---:|---:|---:|---:|---:|
| On-premises default | 1,964.50 | 2,028.10 | 1,251.88 | 104.32 | 16.3 |
| AWS US East | 214.16 | 277.76 | 131.11 | 10.93 | 16.3 |
| Same, 2 million requests/month | 214.16 | 277.76 | 131.11 | 5.46 | 16.3 |
| Same US East baseline, only ES-PY-21 enabled | 214.16 | 277.76 | 131.11 | 10.93 | 96.9 |
| AWS Stockholm | 214.16 | 277.76 | 17.85 | 1.49 | 16.3 |
| AWS Mumbai | 214.16 | 277.76 | 212.28 | 17.69 | 16.3 |
| US East, 60% CPU instead of 30% | 245.61 | 309.21 | 144.18 | 12.02 | — |
| US East, 100 GB/month | 330.56 | 457.76 | 205.94 | 17.16 | — |

Each US East variation starts from the first US East row. The last two rows use `estimate`, which omits Eco-Score. Filtering the US East scan to one rule also reduced hypothetical savings from 41.08 to 0.13 kg CO₂e/year without changing a line of code. A higher score or lower SCI alone cannot demonstrate lower total emissions.

Reproduce from `ecoscan-cli/` in a local environment without upload credentials or export endpoints. Substitute the other profile names or append `--rule ES-PY-21` to the first scan.

```sh
cargo build --locked
cli=target/debug/ecoscan
"$cli" rules verify
"$cli" rules coverage
"$cli" scan tests/fixtures --no-history --profile aws-us-east-1 -f json
"$cli" scan tests/fixtures --no-history --profile aws-us-east-1 --requests 2000000 -f json
"$cli" estimate tests/fixtures --profile aws-us-east-1 --cpu-util 60 -f json
"$cli" estimate tests/fixtures --profile aws-us-east-1 --payload-gb 100 -f json
cargo test --locked --test extended scan_separates_static_score_from_modeled_intensity
```

### How strong was the evidence?

- **SCI.** [ISO/IEC 21031:2024](https://www.iso.org/standard/86612.html) specifies SCI. The [public GSF specification](https://sci.greensoftware.foundation/) permits modeling and measurement. It requires accounting for significant supporting components, consistent functional units, allocated embodied emissions and comparable baselines. Ecoscan implements the core arithmetic and some disclosure. The default single profile cannot demonstrate a complete application boundary.
- **Power and hardware.** [Cloud Carbon Footprint](https://www.cloudcarbonfootprint.org/docs/methodology/) supports the 0.392 W/GB estimate and utilization modeling. Its usage-based approach includes more resource classes. The review found no per-SKU calibration evidence for Ecoscan's power tables, fixed frequency exponent or assumed hardware footprint. The default four-year allocation is a scenario.
- **Data transfer.** The [Sustainable Web Design Model](https://sustainablewebdesign.org/estimating-digital-emissions/) breaks operational kWh/GB into data center 0.055, network 0.059 and device 0.080, plus three embodied terms. Ecoscan calls the entire sum network energy and adds separately modeled compute. This risks overlapping data center emissions. Applying the server grid to remote devices and manufacturing also distorts region comparisons.
- **Languages.** Selected ratios match [Pereira et al., Table 4](https://greenlab.di.uminho.pt/wp-content/uploads/2017/10/sleFinal.pdf). [Later controlled research](https://arxiv.org/abs/2410.05460) identifies implementation, CPU and memory confounders. The damping formula and applying the multiplier to hardware manufacturing need independent support. A same-profile Python-to-Rust comparison reported 12.44% lower total CO₂e without running either application.
- **Savings.** [Severity weights and category caps](src/carbon.rs) generate potential reductions. AI findings feed the network bucket. Execution frequency, workload share and actual GPU draw are unknown. No measured before/after dataset supporting these percentages was found in the CLI.

### Were rules implemented?

[Registry](src/registry.rs) and [verification](src/review.rs) reported 334 entries, 307 unique IDs, 23 targets and 78 IDs with native positive/negative examples (25.4%). The remaining 229 lack that specific paired check. Other unit and integration tests exist. Three IDs are explicitly catalog-only (`GCI519`, `GCI520`, `GCI602`). Of the 334 entries, 175 are marked approved, 139 in progress, 16 open PR and 4 deprecated. There are 88 custom entries. These labels do not establish independent approval, field accuracy or emissions savings.

| Check | Evidence and limit |
|---|---|
| ES-PY-21 | The [detector examples](rules/native.inc) and [additional tests](tests/sourced_rules.rs) cover counting a fresh Django QuerySet. [Django guidance](https://docs.djangoproject.com/en/5.2/topics/db/optimization/#use-queryset-count) supports counting directly when rows will not be reused. Verify actual query counts and rows fetched. |
| RGESN-4.2 | [HTML checks](src/engine/html_css.rs) look for infinite scrolling, consistent with [RGESN 2024 §4.2](https://en.arcep.fr/uploads/tx_gspublication/general_policy_framework_for_the_ecodesign_of_digital_services_version_2024.pdf#page=63). Markup alone cannot establish runtime behavior. |
| WSG-4.3 | [JS detection](src/engine/javascript.rs) flagged a two-line file containing `const app = express();` and `app.listen(8080);`. Adding only `// compression is disabled` removed the finding. The rule also cannot see compression at a proxy. Verify response headers and wire bytes. |
| WSG-3.9 | The [implemented check](src/engine/dead_code.rs) finds unused assets. [W3C's December 2026 §3.9](https://www.w3.org/TR/2026/NOTE-web-sustainability-guidelines-20261214/) covers media queries. Retain stable local IDs and version external mappings separately. |

### Reproduce the telemetry and detector errors

Run these synthetic examples from `ecoscan-cli/` with the same local-only setup. The temporary database isolates telemetry from real scans.

```sh
example=$(mktemp -d)
printf 'kepler_container_cpu_joules_total{container="example"} 3600\n' > "$example/sample.prom"
"$cli" correlate --source kepler --file "$example/sample.prom" --calibrate \
  --db "$example/history.db" -f json
printf 'const app = express();\napp.listen(8080);\n' > "$example/app.js"
"$cli" scan "$example/app.js" --no-history --rule WSG-4.3 -f json
echo '// compression is disabled' >> "$example/app.js"
"$cli" scan "$example/app.js" --no-history --rule WSG-4.3 -f json
```

### Original priority fixes and acceptance criteria

1. **Block invalid telemetry.** [Prometheus import](src/telemetry.rs) treated a synthetic `kepler_container_cpu_joules_total 3600` as 3,600 W and extrapolated 31,536 kWh/year. [Kepler](https://sustainable-computing.io/kepler/design/metrics/) distinguishes joule counters and watt gauges. Require timed deltas with reset handling or reject isolated counters. A 3,600 J increase over an hour must yield 1 W. Filter overlapping series, retain timestamps and compare identical boundaries. [Correlation](src/main.rs) currently takes the latest scan's prediction even when another scan ID is selected.
2. **Validate profiles and provenance.** Reproduced `azure-uk` resolving to East US and `us-wrong` silently selecting on-premises. Reject unknown names and incompatible provider/SKU combinations. Version grid factors with zone, year, source, type and observation time. [CCF Appendix V](https://www.cloudcarbonfootprint.org/docs/methodology/) lists about 365.13 and 951.82 g/kWh for AWS US East 1 and Mumbai, versus 415.76 and 708 here. Resolve source years and methods before replacing values. Neither table establishes today's local intensity.
3. **Reconcile system boundaries and reporting.** Separate host, network, client and manufacturing terms. Use each component once. Require the same inputs and rounding across scan, estimate, comparison, watch and history replay. Currently watch and replay rebuild from a preset and can lose overrides. Preserve the full scenario and version any calculation changes.
4. **Model actual work over time.** Collect provisioned capacity, active and idle intervals, energy, storage, bytes, accelerator and downstream service activity by region. Sum interval emissions and allocated manufacturing across components, then divide once by completed business units. Validate against meters or provider usage for idle, normal and peak traffic. Report missing components and uncertainty.
5. **Validate each rule before claiming savings.** Add counterexamples per language, pin guidance versions and review false positives and missed cases on independent projects. Follow [AWS guidance on evaluating improvements](https://docs.aws.amazon.com/wellarchitected/latest/sustainability-pillar/evaluate-specific-improvements.html). Repeat baseline and candidate runs with identical inputs, hardware, OS, runtime, functional output and latency targets. Report total energy, emissions per completed unit and variability alongside changes in resource use. Keep unvalidated savings advisory.
