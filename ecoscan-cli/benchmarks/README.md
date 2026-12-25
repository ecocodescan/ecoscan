# Ecoscan rule benchmarks and energy ranges

See [confidence and electricity reporting](../CONFIDENCE.md) for meter inputs, empirical validation and 95% intervals for matched energy savings.

A rule identifies a possible improvement. The quantity to measure is **the difference in resources used to deliver equivalent work**. The same change can help, do nothing, or cost more. No finding imposes a finite upper limit on executions unless the application or experiment supplies one.

## Inspect every rule

Run from `ecoscan-cli/` after `cargo build --locked`.

```sh
target/debug/ecoscan rules ranges GCI105 --samples benchmarks/m2-python.json
target/debug/ecoscan rules ranges --samples benchmarks/m2-python.json > ranges.json
target/debug/ecoscan rules verify
```

The [input catalog](../src/rule_inputs.toml) covers 307 IDs and 334 entries in 39 groups. Each ID maps to one proposed test plan. The output separates language variants, including entries sharing an ID. Catalog-only checks still require manual review. Omitting `--samples` shows the plans with null measurements. Findings never inherit numbers from another language or machine.

## How to choose input sizes

Prefer the actual program's valid limits and traces. Record count, element width, data distribution and frequency together. Include empty inputs if valid, first and last matches, passing and failing branches, hot and cold caches, idle and saturation. Preserve the joint distribution of these conditions in a production replay. For unbounded loops, use a time budget and say where the run stopped.

These are **published test cases** that can guide specific experiments. Any extra sizes, cross-language adaptations, data shapes, limits and synthetic loads in the catalog are Ecoscan proposals. They carry no assumed production frequencies.

| Reference | What it supplies |
|---|---|
| [Microsoft concatenation example](https://learn.microsoft.com/en-us/troubleshoot/developer/visualstudio/csharp/language-compilers/string-concatenation) | 5,000 appends of 30 characters in C#. We reuse the shape, not a performance result, in Python. |
| [Python timeit](https://docs.python.org/3/library/timeit.html) | An example joining 100 converted numbers. Our 100 equal fragments are a different workload. Benchmark repetitions and inner loop iterations are distinct. |
| [TechEmpower multiple queries](https://github.com/TechEmpower/FrameworkBenchmarks/wiki/Project-Information-Framework-Tests-Overview) | 1, 5, 10, 15, 20 keyed queries. The protocol accepts up to 500. Our in-memory SQLite experiment isolates local work and does not replicate the network benchmark. |
| [PostgreSQL pgbench](https://www.postgresql.org/docs/current/pgbench.html) | 100,000 account rows per scale factor. Use an isolated database with representative schema, indexes and selectivity. |
| [YCSB workload A](https://github.com/brianfrankcooper/YCSB/blob/master/workloads/workloada) | Mixed reads and updates, skewed keys and fixed record fields. |
| [JS framework benchmark](https://github.com/krausest/js-framework-benchmark) | Table operations at 1,000 and 10,000 rows. |
| [SPECpower](https://open.spec.org/power/docs/specpower_ssj2008-run_reporting_rules/), [MLPerf Inference](https://mlcommons.org/benchmarks/inference-datacenter/) and [Android Macrobenchmark](https://developer.android.com/topic/performance/benchmarking/macrobenchmark-metrics) | Load sweeps, service quality constraints and supported device measurement methods. Use the relevant workload and device. |

A conditional count can sometimes be proved. With n positive keyed lookups replaced by a single equivalent query there are n−1 fewer queries, or 0–19 in the five query cases. With n equal 30-byte fragments and a **fresh full copy on every append**, the difference in bytes written versus one final write is 30 × n × (n−1) / 2. At n = 1 and 5,000 this gives 0 and 374,925,000 bytes. Runtime buffer reuse, encodings, object overhead and intermediate uses can invalidate the copy model. Neither formula specifies CPU time or joules.

## Local results

[Raw samples](m2-python.json) and [reproduction script](python_pairs.py) cover 22 Python rule patterns, 74 input cases and 592 paired batch observations. The host was an Apple M2 running CPython 3.9.6 with SQLite 3.54.0. The inputs are synthetic. Process CPU time was measured locally using `process_time_ns`. There was no external energy meter. **No joules or carbon savings were measured.**

```sh
python3 benchmarks/python_pairs.py --cpu "replace with actual CPU model" > local-pairs.json
target/debug/ecoscan rules ranges ES-PY-15 --samples local-pairs.json
```

For each case the script checks equal return values, calibrates a common batch size, then alternates run order for eight pairs in one warm process. It measures the functions including call overhead, with prepared inputs outside the timed section. This tests representative operations independently of detector syntax. The regex cache is warm. Logging is disabled. The strings already exist in a tuple. SQLite has no remote round trips. Run order, runtime version, background contention and thermal state can change results. The batches are not independent host repetitions.

The figures below are the smallest and largest **case medians of paired CPU differences** in microseconds per invocation, rounded to three decimals. Each pair is baseline minus candidate. Negative numbers mean the candidate took more CPU time. Each row weights cases equally. Use the CLI for the full spread within a case. These extrema are neither confidence intervals nor guaranteed bounds.

| Rule | Operation | Cases | Minimum µs | Maximum µs |
|---|---|---:|---:|---:|
| GCI72 | SQLite keyed queries vs one batch | 5 | -0.704 | 12.488 |
| GCI74 | SQLite column projection | 3 | 0.271 | 380.125 |
| GCI97 | Square vs multiply | 3 | 0.125 | 599.219 |
| GCI103 | Dictionary key iteration | 3 | 0.050 | 25.641 |
| GCI105 | String append vs join | 3 | 0.050 | 192.398 |
| GCI108 | Front insert vs deque | 3 | -0.014 | 3841.500 |
| GCI109 | Parse failures vs decimal guard | 3 | -0.103 | 1076.188 |
| GCI111 | Disabled debug formatting | 3 | 0.064 | 398.750 |
| GCI114 | Index vs direct iteration | 3 | 0.099 | 65.812 |
| GCI115 | Append loop vs comprehension | 3 | -0.003 | 88.969 |
| GCI404 | Eager vs lazy squares in sum | 3 | -20.469 | -0.014 |
| GCI620 | Hoist invariant square root | 3 | -0.072 | 225.656 |
| ES-PY-01 | Range length | 3 | 0.064 | 37.329 |
| ES-PY-02 | Range sum | 3 | 0.058 | 11.781 |
| ES-PY-03 | Range traversal | 3 | 0.063 | 22.297 |
| ES-PY-04 | Tuple from range | 3 | 0.040 | 4.836 |
| ES-PY-05 | Minimum of range | 3 | 0.062 | 7.703 |
| ES-PY-06 | Maximum of range | 3 | 0.061 | 8.984 |
| ES-PY-07 | Set from range | 3 | 0.061 | 6.094 |
| ES-PY-14 | Reuse compiled regex | 3 | 0.222 | 1169.375 |
| ES-PY-15 | Short-circuit any | 6 | -7.484 | 103.320 |
| ES-PY-16 | Short-circuit all | 6 | -5.469 | 103.361 |

For ES-PY-15 with 5,000 items, the first-match case saved 103.320 µs while the absent-match case cost 7.484 µs. In GCI404 the generator consumed more CPU in all three fully consumed cases. A memory benefit remains possible. [Empirical Android refactoring research](https://arxiv.org/abs/2509.26031) also reports results that depend on the changes and their order.

## Collect energy pairs

Use one file per hardware, runtime, meter boundary and protocol. The following numbers are invented to illustrate the schema.

```json
{
  "hardware": "synthetic dedicated server",
  "runtime": "CPython test fixture",
  "unit": "successful response",
  "protocol": "Synthetic repeated equal-load tests with identical outputs",
  "energy_source": "Synthetic server AC input including idle, no cooling",
  "samples": [
    {
      "id": "GCI105", "language": "python", "input": "100 fragments", "batch": 1000,
      "energy_j": [[2.2, 1.9], [2.1, 2.2], [2.3, 2.0]]
    }
  ]
}
```

1. Record two or more matched pairs per case. Choose independent repetitions based on pilot variability and the smallest effect worth detecting. Keep correct results, errors, traffic, latency targets and work units comparable. The importer checks arithmetic and identity. The operator verifies experimental equivalence.
2. Enter each observation as `[baseline, candidate]` in the same order regardless of run order. Normalize readings **before import** by dividing each run's counter delta by its successful units. `batch` describes the operations in the timed batch and is never used as a second divisor. Use `energy_j`, `cpu_ns` or both. An energy source describing the meter and boundary is required for joules.
3. Inspect observed minima, medians and maxima for baseline, candidate and paired differences. Compute the difference before summarizing. A negative delta is a regression. Missing or partial observations remain visible. Repeated results can be identical when a meter lacks resolution.
4. Separate measurement uncertainty from workload variation. Report meter resolution and calibration error. When each observation has absolute error e, a conservative error bound on the paired difference is 2e before sampling uncertainty. For independent run pairs also report an interval on the effect. If uncertainty includes zero, withhold a savings claim. [Kalibera and Jones](https://arxiv.org/abs/2007.10899) discuss performance effect intervals.
5. Recheck changes together at service level. Never sum isolated rule savings across shared loops, overlapping SQL calls or correlated findings. Include the idle floor, transferred work, retries, cache effects and autoscaling. A fixed reservation can persist after CPU work falls.

## Interpret other Ecoscan ranges

- `estimate`, annual scan reports and `compare` include `cpu_load_range_kwh_year`. The two endpoints vary CPU utilization from 0% to 100% at fixed clock ratio, memory, PUE, network volume and provisioned hours. This isolates one model assumption. At zero CPU the same request volume may be infeasible. These numbers cannot bound a fleet that adds replicas.
- `sci --energy-error-kwh` reports `energy_bounds_kwh` and SCI bounds conditional on the supplied error. Grid intensity, embodied allocation and success count remain fixed.
- `measure` preserves observed totals for a window. Compare multiple matched windows for variation. A lone observation supplies no repeatability range. The [deployment protocol](../METHODOLOGY.md) covers actual electricity supply, allocation and validation.
