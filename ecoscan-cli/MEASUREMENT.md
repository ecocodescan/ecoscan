# Measuring a deployment with Ecoscan

See [confidence and electricity reporting](CONFIDENCE.md) for meter inputs, empirical validation and 95% intervals for matched energy savings.

A repository describes code. To calculate the footprint of a running service, identify which resources served it, how much energy they used, which electricity supplied them, and the work completed over the same period. Ecoscan asks for these inputs. It does not provision a collector, inspect a cluster, fetch grid data or infer an energy mix from time of day.

See the [research and measurement protocol](METHODOLOGY.md) for meter selection, cloud allocation, electricity sources and how to test a code change.

## Start here

Run from `ecoscan-cli/` after `cargo build --locked`. Use `measure` to answer the questions once. Choose a new output file. Keep telemetry and inventory files private.

```sh
target/debug/ecoscan measure --save deployment.json
target/debug/ecoscan measure --input deployment.json
target/debug/ecoscan scan . --measurement deployment.json --no-history -f json
```

To try synthetic data first, run `target/debug/ecoscan measure --input examples/solar-grid.json`. The same CLI is available in the [container](README.md#docker).

```sh
docker run --rm -it --network none localhost/ecoscan-cli:local measure
docker run --rm --network none --read-only -v "$PWD/examples:/workspace:ro" \
  localhost/ecoscan-cli:local measure --input solar-grid.json
```

| Need | Command and scope |
|---|---|
| Code quality only | `scan .` omits carbon unless a profile is configured. The Eco-Score remains a static review metric. |
| Prompts alongside a scan | `scan . --carbon` without a configured profile prompts for a window. With a configured profile it expands the annual scenario. |
| Reusable real-world inputs | `measure --input FILE` or `scan . --measurement FILE -f json`. The explicit inventory supersedes a configured preset. CLI profile overrides conflict with the file. |
| CI threshold | Add `--max-sci 50` to a measurement scan with unit `requests`. This caps grams CO₂e per 1,000 requests. Missing SCI fails the gate. Invalid inputs exit 2. A failed gate exits 1. |
| Single already allocated observation | `sci` accepts E, I, M, R and sources. Its optional error bounds cover energy only. |
| Annual planning | `estimate . --profile NAME`, `scan . --profile NAME`, `compare FROM TO`, or `bench --profile NAME -- COMMAND` use preset assumptions. Selecting a profile opts into those assumptions. Inspect the profile before use. |

Window results are local. Full scans can retain the supplied inventory, file paths and results in SQLite. Use `--no-history` to skip this and `history --show ID -f json` to replay a saved result. The annual API and OTLP fields cannot represent the time series. Existing scan metadata delivery settings still apply to static findings. Standalone `measure` does not upload. JSON and terminal scans support window results. The HTML and Markdown renderers cover annual scenarios only.

## Workload and idle observations

Use the [workload guide](WORKLOAD.md) to compare runtime implementations at a fixed arrival rate, examine CPU and memory counters, inspect Kubernetes or Compose settings, and separate idle energy from avoidable consumption. `measure --operations` adds activity questions. `measure --input examples/quiet.json` illustrates a zero-completion window. Activity evidence is required for zero completions. The result retains total energy and emissions with null SCI, and cannot satisfy an SCI gate.

## What to collect

1. Choose a functional unit such as one successful request, completed order or training run. Enter the total over the exact day, calendar month or other period. For 10 million requests enter 10000000, once for the whole service. Do not sum the same requests across tiers or multiply by an assumed number of days.
2. Inventory distinct resources including compute pools, databases, accelerators, persistent storage, load balancers, network paths, shared infrastructure and relevant clients. Record exclusions with reasons. Include idle reservations. Describe on-premises or cloud hosting, provider, Docker/Kubernetes/VM, region, CPU model, memory, GPU, OS, runtime and scaling policy for each. These labels help reproduce comparisons. They do not justify universal electricity multipliers.
3. Use timestamps with UTC offsets. Each component starts at the reporting start. Each interval begins at the preceding end and must finish within the window. Cover the entire window. Split on intensity, supply share, power, allocation or replica changes. A fully released interval uses zero replicas, zero facility kWh, empty supplies and the actual allocated embodied grams.
4. Select one energy method per component interval. Prefer allocated meter totals. If the only evidence is a model, identify the model, calibration and limitations in `energy_source`. Do not add CPU, GPU or network estimates that a meter already covers.
5. Enter physical supply shares totaling 100% and g CO₂e/kWh for that region and time. Record factor vintage, time, data source, location and type in `evidence`. Use consistent lifecycle or direct factors. Do not substitute a renewable certificate for physical delivery or subtract solar exports. A grid consumption factor already includes its grid mix. Add only separately metered behind-the-meter electricity consumed by this workload. Trace storage to charging time and losses upstream when relevant. If the matching data are missing, obtain it before reporting.
6. Allocate embodied carbon from a manufacturer environmental declaration, a documented lifecycle model or an existing allocation. Keep a record of lifespan, sharing and omitted hardware. Do not silently substitute zero when unknown.

### How solar changes the result

[This example](examples/solar-grid.json) has invented factors for checking the arithmetic. Its first hour draws 0.25 kWh including cooling. The second draws 0.50 kWh after scaling to two nodes.

| Local interval | Electricity supply | Intensity in g CO₂e/kWh | Operating g CO₂e | Allocated manufacturing g CO₂e |
|---|---|---:|---:|---:|
| 08:00–09:00 | 80% on-site solar at 50, 20% grid at 800 | 200 | 50 | 10 |
| 09:00–10:00 | 100% grid at 800 | 800 | 400 | 20 |

At the same 0.25 kWh, the first hour on grid alone would emit 200 g operationally. The supply mix explains a 150 g difference. For the two observed example hours together, 450 g operational plus 30 g manufacturing divided by 10,000 requests gives **48 g CO₂e per 1,000 requests**. The effective electricity intensity is 450 / 0.75 = 600 g/kWh. A simple average of the two intensities would give 500 and undercount emissions.

### Equations

For component c, interval t and supply s, use consumed energy E in kWh, physical supply fraction f and factor I in g CO₂e/kWh.

```text
Operating grams = Σ(c,t) E(c,t) × Σ(s) [f(c,t,s) × I(c,t,s)]
Hardware grams  = Σ(c,t) host kg CO₂e × 1000 × replica-hours × reserved fraction / lifetime hours
SCI             = (operating grams + allocated embodied grams) / completed units
```

Either enter `embodied.kind = allocated` with total `grams`, or `hardware` with `host_kg`, `share_per_replica` and `lifetime_hours`. Model the same physical host only once across overlapping allocations. Input shares use fractions except supply `percent`, which uses 0–100.

| Energy kind | Required inputs and calculation |
|---|---|
| `facility` | Allocated `kwh` for the full fleet including facility overhead. |
| `meter` | Fleet `(end_kwh − start_kwh) × pue` from cumulative readings. Use PUE 1 if overhead is included. |
| `it` | Fleet `kwh × pue`. Enter site power usage effectiveness for that period. |
| `power` | Per-replica average `watts × replica-hours × pue / 1000`. |
| `linear` | Per-replica watts = `idle_w + (peak_w − idle_w) × load_pct / 100`, then apply the power formula. Use only for a validated two-point approximation. |
| `shared` | `[idle_it_kwh × reserved_share + (host_it_kwh − idle_it_kwh) × usage_share] × pue`. Use one fleet total and two evidenced fractions. |
| `network` | `(ingress_gb + egress_gb) × kwh_per_gb` for an independent transport segment. |
| `bandwidth` | Actual mean bidirectional `mean_mbps × seconds / 8000 × kwh_per_gb` in decimal units. Link capacity is unsuitable. |
| `codecarbon` | Difference of cumulative kWh at interval endpoints. |
| `kepler` | Counter difference in joules divided by 3,600,000 or trapezoidal integral of power in watts over seconds divided by 3,600,000. Multiply IT energy by `pue`. |

Only per-replica power and hardware allocation use replica counts as multipliers. Fleet energy already includes the instances in the supplied boundary. For time-varying PUE or load, split the intervals. For different host types, use separate components.

## Telemetry inputs

Replace an interval's `energy` object with one of the following. File paths resolve relative to the inventory file, or the working directory for unsaved prompts. Preserve raw exports with the calculation. Do not combine two collectors for the same energy.

**CodeCarbon** supports Python jobs and local experiments. Supply `emissions.csv` or cumulative live CSV with `run_id`, `duration` in seconds and `energy_consumed` in kWh. Use the actual run start including offset. Durations must align to the interval edges at millisecond resolution. A final-only row covers the whole run. To split a run across grid changes, provide cumulative readings at those changes.

```json
{"kind":"codecarbon","file":"emissions.csv","run_id":"job-42","run_start":"2026-06-01T08:00:00+05:30","applied_pue":1.25}
```

`applied_pue` declares the factor already included. The CLI checks a CSV `pue` column when present. It never inflates CodeCarbon kWh a second time or adds its reported emissions to recalculated emissions. Verify the backend and tracking mode. [CodeCarbon output definitions](https://docs.codecarbon.io/3.3/reference/output/) distinguish metered components from modeled RAM and fallback estimates.

**Kepler on Linux** supports Kubernetes and host-level attribution where counters are available. Export a Prometheus range query as JSON with `status=success`, `data.resultType=matrix`, original metric name in `metric.__name__` and `values` containing Unix seconds and numeric text. Select a single resource scope and hardware zone. For example, use `kepler_node_cpu_joules_total{zone="package"}` where available. CPU package measurements do not cover the entire facility. Include unmeasured components separately.

```json
{"kind":"kepler","file":"nodes.json","distinct_by":"instance","max_gap_seconds":60,"pue":1.2}
```

For one series omit `distinct_by`. For a fleet, select a unique resource label and confirm that every selected series is disjoint. Each must cover both endpoints. Split short-lived replicas into components with explicit off intervals. The importer rejects mixed metric names or zones, ambiguous identities, negative values, counter decreases and gaps above the supplied limit. Prometheus resampling can mask stale scrapes. Check scrape health and export cadence. [Kepler's metric reference](https://sustainable-computing.io/kepler/design/metrics/) explains why summing overlapping CPU zones is unsafe.

`correlate` remains a snapshot importer. It accepts power gauges and CodeCarbon CSV, deduplicates cumulative rows by run and associates readings only when `--scan-id` is supplied. A single joule observation cannot determine power. Use `measure` for interval energy. No live agents are installed by the CLI.

## Research and design choices

- [ISO/IEC 21031](https://www.iso.org/standard/86612.html) and the [public SCI specification](https://sci.greensoftware.foundation/) provide the accounting basis. Include significant supporting systems and compare equivalent work with the same method. The [GSF Impact Framework](https://github.com/Green-Software-Foundation/if) is the closest general reference for composing component-level observations and models. The implementation here runs locally in Rust.
- For Linux and Kubernetes use [Kepler](https://github.com/sustainable-computing-io/kepler). For instrumented application runs use [CodeCarbon](https://github.com/mlco2/codecarbon). [Container-level energy observability research](https://arxiv.org/abs/2504.10702) and [CNCF's Kepler engineering write-up](https://www.cncf.io/blog/2026/06/30/kepler-re-architected-improved-power-accuracy-and-a-community-call-to-action/) motivate verifying the hardware boundary and attribution against independent measurements.
- [Cloud allocation research](https://arxiv.org/abs/2406.09645) motivates separating reservations and active use. The shared method above is a simplified allocation model. [Cloud Carbon Footprint](https://github.com/cloud-carbon-footprint/cloud-carbon-footprint) is a reference for usage-based estimates. [Boavizta](https://github.com/Boavizta/boaviztapi) supplies hardware modeling references. No provider or hardware database is contacted automatically.
- [Carbon-aware datacenter research](https://arxiv.org/abs/2106.11750) and [Google Cloud's explanation](https://cloud.google.com/blog/topics/sustainability/developers-guide-understanding-carbon) show why location and time matter. [Electricity Maps](https://app.electricitymaps.com/docs/concepts/emission-factors) explains direct versus lifecycle factors. Disclose the same basis across supply sources. Use measured or historical observations for retrospective reporting and clearly label forecasts used for planning.

The [integration tests](tests/measurement.rs) exercise arithmetic and input handling with synthetic data. They do not establish hardware accuracy or certify compliance. Check measured kWh against a facility or rack meter under idle, normal and peak loads. Repeat experiments with the same business outcomes and latency constraints before claiming savings.
