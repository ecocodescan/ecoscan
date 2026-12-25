# Ecoscan API energy and carbon methodology

See [confidence and electricity reporting](CONFIDENCE.md) for meter inputs, empirical validation and 95% intervals for matched energy savings.

**Measure electricity over the same time window as successful requests.** A repository identifies code worth investigating. To quantify a deployment, tie that code revision to a running service, its allocated infrastructure, its observed load and its electricity supply.

This is a recommended measurement protocol. The [measurement guide](MEASUREMENT.md) and [workload guide](WORKLOAD.md) describe available commands. The [implementation priorities](#implementation-priorities) describe gaps. No production measurements or accuracy claims are implied by the examples.

## Decide which question the result answers

| Question | Evidence | Defensible output |
|---|---|---|
| Where might the code waste work? | Local source and configuration, `ecoscan scan .` | Findings and static score |
| How much energy did this API use? | Time-aligned inventory and meters, `ecoscan measure` | kWh within a declared boundary, with any allocations identified |
| Did a change help? | Repeated equivalent tests, `ecoscan workload` | J per successful request, service quality and uncertainty |
| What if we moved it? | Matched measurements on both deployments, or explicit `estimate` / `compare` scenarios | Observed deployment difference or conditional projection |
| What did a cloud provider attribute to us? | Provider account or project report | Provider-allocated CO₂e at its published granularity |

Keep the categories separate. The [annual model](src/carbon.rs) uses a load curve, allocated RAM, operating hours, PUE and network volume. Request count sets the denominator. A severity weight can change hypothetical savings even if the flagged line never executes. The [local benchmark](src/bench.rs) times a command and estimates power. Neither result establishes the electricity saved by a fix.

## 1. Define the boundary and the unit of work

Use the [Green Software Foundation SCI specification](https://sci.greensoftware.foundation/) and [ISO/IEC 21031:2024](https://www.iso.org/standard/86612.html) as the accounting basis. The choices below are recommendations for APIs. They do not imply certification.

1. Choose a window with explicit UTC offsets. Record the release, service, project or account, region, site, cluster, node, workload IDs, runtime and scaling policy. Join deployment records to telemetry by resource ID and time. A laptop location or Terraform region alone is insufficient.
2. Define one success, for example one correctly completed checkout. Count it once at the service boundary. Include energy for errors, retries, speculative work, queue draining, replicas, reserved idle time and background tasks. A retry of the same operation cannot create another success.
3. Inventory the API, sidecars, load balancers, cache, databases, queues, storage, accelerators, observability and network paths. Disclose omitted dependencies, client devices and any uncertainty about shared services. Specify whether the result covers the server only or the end-to-end service. Use the same scope for comparisons.
4. Keep traffic and energy aligned. Record arrivals, completions, dropped requests, concurrency, latency percentiles, payload sizes, endpoint mix, cache hits, batch sizes and replica changes. Split intervals at changes in power regime, host, electricity source or grid factor. Preserve high-resolution source readings. Never multiply a fleet meter by the replica count again.

For four independent copies of an API, report four results. If they jointly serve a single workload, divide the sum of their emissions by the number of unique successful requests. Deduplicate failover and cross-region retries. Averaging four regional rates without traffic weights can be misleading.

## 2. Choose the best energy evidence for each component

| Evidence | Calculation and limits |
|---|---|
| Facility or dedicated circuit meter | Difference of cumulative kWh readings. Confirm the equipment covered. Facility readings containing cooling already include that overhead. |
| Server AC input, metered rack outlet or validated management controller | Use cumulative readings or integrate real power over time. Calibrate management sensors against an independent meter. Account for both feeds on redundant supplies. Allocate shared hosts before applying facility overhead. |
| Hardware energy counters | Use differences of cumulative joules per distinct physical domain. Divide by 3,600,000 for kWh. Label a CPU package result as partial when memory, storage, fans or other devices are outside it. |
| Host energy allocated to a VM, pod or process | Retain the measured parent total, allocation rule and unassigned remainder. Report allocated energy even if the parent meter is precise. |
| Locally calibrated estimate | Train against a reference meter on matching hardware. Publish held-out error and supported load range. Keep preset-only results in planning reports. |
| Only provider CO₂e or source code available | Preserve available evidence. Leave kWh unavailable. A blended carbon total can include manufacturing and multiple power sources, so dividing it by a regional factor cannot recover server electricity. |

For a cumulative joule counter use the end minus start over the same domain. For an instantaneous watts gauge use the trapezoid rule with actual timestamps. For an interval-average watts gauge use the average times its interval duration.

```text
E_IT (kWh) = Σ [(W_i + W_next) / 2 × elapsed_seconds] / 3,600,000
E_facility = E_IT × PUE
PUE        = total facility electricity / IT electricity
```

Use site and period matched [PUE](https://www.thegreengrid.org/node/372) only for IT readings. Record if an annual site ratio substitutes for interval data. A CPU counter multiplied by PUE still omits unmeasured IT equipment. If a meter covers the host, use CPU, RAM, GPU and disk counters as diagnostics. Adding them again double counts energy.

Validate clock alignment, units, sensor resolution, coverage, duplicate identities, missing scrapes, counter resets and wraps. Recover a wrap only when the range and sampling cadence make the delta unambiguous. Otherwise split or exclude the affected window and disclose missing time. [Linux powercap](https://docs.kernel.org/power/powercap.html) documents energy counters and their ranges. [Kepler's zone documentation](https://sustainable-computing.io/kepler/design/metrics/) explains the overlap between package and core counters. [RAPL in Action](https://research.aalto.fi/en/publications/rapl-in-action-experiences-in-using-rapl-for-power-measurements/) evaluates the relationship between counters and plug power.

### Shared CPU, RAM and idle capacity

For one host and interval, estimate the idle floor at the same hardware configuration and power policy. Use the [shared input](MEASUREMENT.md) with quantities in IT kWh.

```text
E_service = E_idle × reserved_share
          + (E_host − E_idle) × active_share
```

For example, a 1.0 kWh host with a 0.4 kWh idle floor, 25% reserved share and 50% active share assigns 0.40 kWh to the API. At PUE 1.20 this is 0.48 kWh. Validate that each set of shares sums to one including unassigned capacity, and that allocated kWh reconcile to the parent. A fully dedicated machine stays charged to its service during quiet periods.

Choose reservation shares from provisioned resources. Allocate dynamic energy by measured activity in disjoint domains where possible. CPU time is a proxy for CPU work and can miss memory or accelerator-heavy traffic. Document any composite weights and test alternative allocations. Keep platform overhead visible. The split follows the approach described in [Carbon accounting in the Cloud](https://arxiv.org/abs/2406.09645). Ecoscan's two-share equation is a simplification.

## 3. Measure load and hardware effects

| Record for every hardware class | Use in validation |
|---|---|
| CPU vendor, model, architecture, socket/core count, SMT, vCPU limits, clock policy, turbo and power caps | Collect busy core-seconds, throttling, steal time, cycles, instructions and frequency. Normalize utilization to the cores actually available. |
| RAM generation, speed, channels, populated DIMMs, capacity and NUMA placement | Track reads and writes at the controller where available, working set, peak RSS, allocations, garbage collection, page faults and swapping. Separate installed capacity from memory traffic. |
| GPU or accelerator model, partitions, memory and power limits | Record device joules or integrated board watts and occupancy. Check whether the host meter already includes them. |
| SSD/HDD, storage tier, IOPS, read/write bytes, NIC speed, retries and network paths | Separate local devices from remote services. Use a transfer coefficient only for documented independent paths and disclose its vintage and coverage. |
| OS, runtime, build flags, GC, container limits, warm-up, cache state, ambient temperature and replica policy | Track changes that could alter energy independently of the code. Include cold starts and autoscaling transitions in representative production tests. |

These variables explain meter readings. They do not each warrant an extra multiplier. [Ghose et al.](https://arxiv.org/abs/1807.05102) measured significant variation across DDR3L modules and workload data. Their results do not supply a universal DDR4 or DDR5 coefficient. Avoid treating TDP as observed power or a fixed W/GB coefficient as measured RAM electricity.

When no whole-host meter is available in production, calibrate on representative hosts in a lab. Begin with an idle floor and a piecewise curve over busy cores. Add frequency, memory bandwidth, storage and device activity only if held-out accuracy improves. Fit total watts or separate disjoint domains, never both. Validate on unseen hosts, days and request mixes. Recalibrate after hardware, firmware or power-policy changes. Flag unsupported inputs instead of extrapolating silently. [Datacenter power modeling research](https://arxiv.org/abs/2103.13308) illustrates calibration at power distribution unit scale. Its reported error cannot be assigned to one API.

## 4. Match electricity to the site and time of use

For a historical footprint, prefer time-matched, location-based average consumption intensity, including imports where available. Keep direct generation factors, lifecycle factors, marginal analyses and market-based procurement claims separate. Document zone mapping, time resolution, year, source version, CO₂ versus CO₂e, and estimated or missing intervals. Use a consistent basis across deployments. See [Electricity Maps on flow tracing](https://app.electricitymaps.com/docs/concepts/flow-tracing) and [emission factors](https://app.electricitymaps.com/docs/concepts/emission-factors).

| Deployment | Evidence to collect |
|---|---|
| GCP Europe | Resolve the exact region and service. Use [Google Cloud Carbon Footprint](https://docs.cloud.google.com/carbon-footprint/docs/methodology) location-based totals for monthly reconciliation by project, product and region. For Finland, [Fingrid](https://www.fingrid.fi/en/electricity-market-information/real-time-co2-emissions-estimate) is a local CO₂ reference. |
| GCP US | Collect the same GCP fields. For independent US estimates use the actual grid zone. [EPA eGRID](https://www.epa.gov/egrid/frequent-questions-about-egrid) subregion rates are a coarser fallback when the physical mapping is known. |
| On-premises India | Collect server or rack readings, facility and IT totals, grid imports, solar self-consumption, generator fuel or output and storage flows. Check the applicable year and weighted average in the [Central Electricity Authority methodology](https://cea.nic.in/wp-content/uploads/baseline/2024/01/User_Guide__Version_19.0-1.pdf). A historical national factor has limited temporal and geographic precision. |
| AWS Singapore | Use [AWS Sustainability monthly CSV reports](https://docs.aws.amazon.com/sustainability/latest/userguide/csv-reports.html) by region, service and scope. Check the [AWS allocation method](https://docs.aws.amazon.com/sustainability/latest/userguide/methodology-allocation.html). [Singapore EMA](https://www.ema.gov.sg/resources/singapore-energy-statistics/technical-notes-glossary) describes local grid emission factors. |

Align provider reports by month, resource scope and emissions category. Use a dedicated project or account where feasible. For shared accounts, record the secondary allocation. Do not add provider totals to bottom-up results for the same resources. A monthly report cannot establish the effect of a ten-minute loop optimization.

For a site with multiple sources, meter electricity **consumed** by source. Include solar used on site and exclude exports. Keep grid imports separate from behind-the-meter generation. Attribute storage discharge to charging sources and account for losses once. For generators, use allocated fuel emissions or an evidenced output factor once. An electricity contract alone does not establish hourly physical supply. Show a mixed-supply site analysis separately from a grid-only SCI comparison when the accounting bases differ.

```text
Interval intensity I = Σ (source share × source g CO₂e/kWh)
Operating grams O    = Σ (component interval kWh × corresponding I)
Hardware grams M     = Σ (device embodied grams × reserved hours / lifetime hours
                           × fraction of device reserved)
J/success            = 3,600,000 × total kWh / successful requests
SCI per 1,000        = 1,000 × (O + M) / successful requests
```

Shares sum to 100% within each interval. Use a manufacturer lifecycle assessment excluding use-phase electricity already counted in O. Retain the hardware allocation even if demand is low. If embodied data are missing, report operational emissions separately and withhold full SCI. If no requests succeed, retain totals and mark rates undefined. The current inventory expects an embodied input, so a partial calculation needs separate reporting until the CLI supports missing terms.

## 5. Verify a change under realistic load

Use `ecoscan rules ranges RULE_ID` for proposed inputs. The [benchmark guide](benchmarks/README.md) includes measured CPU ranges, limitations and the paired energy input format.

Adapt the idle and multiple-load design in [SPECpower's run rules](https://open.spec.org/power/docs/specpower_ssj2008-run_reporting_rules/). This is a service experiment, not a SPEC score.

1. Capture representative arrival traces and request sizes. Include idle, typical, peak, burst and scale-down periods. A useful initial sweep is 10%, 25%, 50%, 75% and 100% of a common sustainable throughput, plus idle. Choose levels from actual demand when available. Keep the offered rates identical for both versions.
2. For string concatenation, sample calls per request, loop trip counts, fragment lengths, encoding and output sizes. Preserve their joint distribution, including the fraction of requests that skip the code. Use synthetic inputs with matching sizes to avoid retaining private content. A literal loop bound can guide tests but cannot supply execution frequency.
3. Change one implementation at a time. Use the same hardware, limits, request trace, dependency behavior, warm-up and cache policy. Verify response bytes and side effects. Keep the load generator off the measured machine. Measure long enough to resolve meter changes and include relevant garbage collection cycles.
4. Alternate or randomize baseline and candidate order in independent pairs. Record p99, success rate, retries, errors and drops. Reject an efficiency claim if the service fails the agreed correctness or latency criteria. Repeat across hosts when claiming fleet-wide effects.
5. For each pair compute the difference in J/success. Report the estimate and a 95% confidence interval across independent pairs, using the paired Student t method when the assumptions hold. Treat repeated samples from one run as correlated. Report instrument and allocation uncertainty separately. If the interval includes zero or plausible systematic errors can reverse the sign, call the result inconclusive. See [Kalibera and Jones on effect size and uncertainty](https://arxiv.org/abs/2007.10899).
6. For annual projections weight matched power differences by observed hours at each deployment and load, including idle and scaling transitions. Multiply each interval's kWh difference by its grid intensity. Recheck the deployed service. Faster code can free CPU time without releasing a server. Count avoided manufacturing only with evidence that hardware provisioning changed.

### Reproduce the arithmetic

Run from `ecoscan-cli/` after `cargo build --locked`.

```sh
target/debug/ecoscan measure --input examples/solar-grid.json
target/debug/ecoscan workload --input examples/concat/study.json
```

The [two-source example](examples/solar-grid.json) yields 0.75 kWh, 450 g operating and 30 g embodied emissions for 10,000 requests, or 48 g CO₂e per 1,000. The [paired example](examples/concat/study.json) uses invented readings for 600 seconds at 100 requests/s with 60,000 successes per run.

| Synthetic run | Server meter | With PUE 1.20 | J/success | Busy CPU ms/success | Memory traffic/success | SCI g/1,000 |
|---|---:|---:|---:|---:|---:|---:|
| Concatenation | 0.030 kWh | 0.036 kWh | 2.16 | 15 | 2.5 MB | 0.2733 |
| Join | 0.025 kWh | 0.030 kWh | 1.80 | 10 | 1.5 MB | 0.2333 |

The 0.36 J difference comes entirely from the supplied meter values. Both runs use 400 g CO₂e/kWh and 2 g of allocated hardware emissions. One synthetic pair proves nothing about the speed or savings of either implementation. The command reads the files. It does not run the API or generate traffic.

## 6. Validate before publishing an accuracy claim

Keep raw time series, meter specifications, calculation version, exact scope, calibration data and test protocol with the report. Separate three uncertainties.

- **Measurement** covers resolution, timing, missing samples and sensor bias. Compare integrated energy against an independent AC meter over the same equipment and period.
- **Allocation** covers shared hosts, idle reservations, missing devices and PUE. Reconcile every parent meter and repeat with plausible alternative shares. Valid host totals alone cannot validate per-container attribution. [Container-level observability research](https://arxiv.org/abs/2504.10702) motivates checking the specific collector version and platform.
- **Carbon factors** cover grid mapping, temporal resolution, supply mix, lifetime and hardware share. Show how results change across credible input ranges. An energy-only error bound does not cover all of SCI.

For held-out windows publish signed bias, MAE in Wh, and weighted absolute percentage error `100 × Σ|predicted − reference| / Σreference` when the reference total is positive. Break results out by hardware and load including idle. Report coverage and worst cases alongside averages. Choose an acceptable error for the decision before testing. No fixed accuracy percentage applies across deployments.

## Implementation priorities

1. Keep rule severity and remediation effort in code review. Retire severity-derived kWh and CO₂ savings from decision-making and label historical results as scenarios. Preserve measured, allocated, calibrated, preset and missing evidence separately for each component.
2. Extend the [inventory engine](src/measure/mod.rs) with meter identities, domain coverage, calibration metadata, resource IDs and missing-term handling. Import deployment and load records by interval. Reconcile parent energy and reject duplicate coverage. Keep the raw observation distinct from allocation and estimation.
3. Repeat [paired workload comparisons](src/measure/workload.rs) at several load levels. The current command calculates intervals at one offered load per study. Keep synthetic regression checks separate from physical validation.
4. Validate one instrumented host first. Then test shared allocation and autoscaling, compare the same workload on each of the four deployments, and reconcile monthly provider reports separately. Publish coverage and residuals before enabling any automatic savings claims.
