# Ecoscan confidence and electricity reporting

Use **observed savings** to describe a particular run, **a confidence interval** to quantify uncertainty in a mean across independent experiments, and **meter error bounds** to describe possible measurement bias. A small interval can coexist with a biased meter. The CLI reports these quantities separately.

## Start with electricity

From `ecoscan-cli/` after `cargo build --locked`, try the [synthetic meter inventory](examples/meter.json).

```sh
target/debug/ecoscan measure --input examples/meter.json
target/debug/ecoscan measure --uncertainty --save site.json
```

The second command asks for real observations. For a cumulative meter, supply start and end readings in kWh for the whole allocated fleet. Split at resets and changes in site, supply mix or facility overhead. If inventory intervals are continuous, reconcile consecutive readings with the raw meter export. The CLI checks each delta individually.

```json
{
  "kind": "meter",
  "start_kwh": 70,
  "end_kwh": 70.5,
  "pue": 1
}
```

The example uses 0.50 kWh in one hour, or 500 W on average across two servers including cooling. It allocates 0.20 kWh to solar and 0.30 kWh to grid imports. In this example, absolute energy error is 0.01 kWh. With fixed 40/60 shares and intensity ranges of 45–55 and 470–530 g CO₂e/kWh, the operating total is 160 g with bounds of 147–173.4 g.

| Result | Interpretation |
|---|---|
| `electricity.by_source_kwh` | Total physical electricity by supplied source label. Use distinct labels for different grids or sites. |
| `electricity.by_method_kwh` | Same total grouped by input method. A supplied power value may itself be modeled. Keep its source description. |
| `electricity.energy_bounds_kwh` | Sum of interval extrema, each computed as allocated kWh ± absolute `energy_error_kwh` with a zero floor. Include meter, allocation and PUE errors in the supplied bound. |
| `electricity.operational_bounds_g` | For each source, multiply like endpoints of energy and intensity by its share. Sum across the window. Supply `intensity_error_g_per_kwh` on each source. |
| `joules_per_success` | Total reported energy × 3,600,000 divided by successful functional units. Undefined at zero completions. |

Missing errors produce null bounds and a missing-input count. Only use zero when justified. Errors are absolute limits on the quantity in question. If two meter readings each have absolute error e, allow up to 2e for their difference unless a calibration model supports a tighter bound. Supply shares and embodied emissions are outside these operating bounds. A model's 0–100% CPU sweep and a single meter interval cannot establish statistical confidence in savings.

## Measure the difference a change makes

Keep input, service behavior, arrival trace and boundaries equivalent. Use independent run pairs, randomize or alternate run order, and decide the sample size and primary comparison in advance. Review the [experiment protocol](METHODOLOGY.md#5-verify-a-change-under-realistic-load). Do not count individual requests, scrapes or inner loop iterations as independent runs.

### Per-rule experiments

Use `ecoscan rules ranges GCI105 --samples study.json`. The [benchmark guide](benchmarks/README.md) describes a study. Add the following fields inside a **sample** for which you have evidence. Replace the description and numbers with actual evidence. These are field examples.

```json
{
  "energy_j": [[2.2, 1.9], [2.1, 2.2], [2.3, 2.0]],
  "energy_error_j": 0.02,
  "evidence": {
    "basis": "metered",
    "independent_pairs": true,
    "equivalent_work": true,
    "design": "Reference to the independent run logs, randomized order and output checks"
  }
}
```

Each pair holds baseline and candidate joules **per unit** in that order. The study must also describe `energy_source`. Keep each hardware, runtime and population separate. The CLI uses separate observations for every rule, language and input case. `energy_error_j` is an optional conservative error per side, so the difference is allowed twice that error. Find the result under `variants[].energy_j.cases[].savings_j_per_unit`. CPU-only studies keep energy null. Existing energy files without design evidence retain descriptive statistics.

### Deployment experiments

In a [workload study](WORKLOAD.md), name the baseline run, give every run a distinct name and inventory file, and add a top-level array of comparisons. Each pair is ordered by implementation, regardless of which ran first. The global baseline still controls descriptive ratios.

```json
{
  "comparisons": [{
    "name": "join versus concatenation",
    "pairs": [["concat-1","join-1"], ["concat-2","join-2"], ["concat-3","join-3"]],
    "evidence": {
      "basis": "allocated",
      "independent_pairs": true,
      "equivalent_work": true,
      "design": "Reference to allocation validation, matched traces and independent run IDs"
    }
  }]
}
```

Run `ecoscan workload --input study.json`. All runs require matching duration, boundary, exclusions and offered load. The CLI rejects repeated run names within a comparison. Each side should retain its component order and deployment configuration across replicates. Failing service levels or response checks excludes the pair and blocks inference for that comparison. Verify identical outputs, run identity, workload mix, allocation quality and independence from original logs. Different filenames alone cannot prove independence.

The output under `comparisons[].savings_j_per_success` uses each run's kWh and **its own** number of successes. Errors are converted to J/success and the two sides' absolute errors are summed, then averaged across pairs. Missing errors on either side prevent a definitive savings or regression classification.

For diagnostics add optional `activity` totals within run `counters` alongside `scope` and `source`. Supported keys are `cache_misses`, `branch_misses`, `context_switches`, `allocated_bytes`, `gc_pause_ms`, `disk_read_bytes`, `disk_write_bytes`, `network_rx_bytes`, `network_tx_bytes`, `retransmissions`, `retries` and `gpu_millijoules`. Use nonnegative whole-number deltas over the same period. The CLI normalizes each by successes. A whole-server meter already covers attached devices, so these counters never increase the electricity total.

### Read the savings result

For each independent pair compute d = baseline − candidate. A positive value means less energy for the same unit of work. A negative value means a regression.

- `best_observed` and `worst_observed` are the largest and smallest paired differences among eligible runs. One pair supplies a point difference only. These extrema are specific to the tested conditions.
- `mean_ci95` is the two-sided [Student t interval](https://itl.nist.gov/div898/handbook/eda/section3/eda3672.htm) for the mean paired difference. For n pairs use mean(d) ± t(0.975, n−1) × sample_sd(d) / √n. The CLI uses statrs for the critical value. A [95% confidence interval](https://itl.nist.gov/div898/handbook/prc/section1/prc14.htm) describes long-run coverage under the assumptions.
- The CLI needs at least two independent, equivalent pairs with resolvable variation and documented `metered` or `allocated` evidence. Two is a mathematical minimum. With few pairs, use this method only when approximately normal differences are plausible. Inspect skew, temporal dependence, meter resolution and outliers. If assumptions lack support, collect more independent blocks and withhold the claim. Multiple intervals are pointwise, with no family-wide correction.
- `synthetic` and `modeled` are valid descriptive bases. Linear power and network coefficient methods block deployment inference. Mark every study containing estimated components accordingly. Unknown design, dependence, mixed configurations or constant differences leave the interval null with a reason. The CLI cannot authenticate operator declarations.
- `sensitivity_bounds` expands the statistical interval by the supplied absolute error. This conservative sensitivity check is distinct from a statistical interval. Result is `savings` only if the lower endpoint remains positive, `regression` only if the upper remains negative, and `inconclusive` if zero remains possible. Missing systematic error is explicit. See [NIST measurement uncertainty](https://pml.nist.gov/cuu/Uncertainty/typeb.html).

## Validate the detector and energy predictions separately

```sh
target/debug/ecoscan evidence --input examples/validation.json
target/debug/ecoscan plan . --evidence examples/validation.json
```

The [example](examples/validation.json) uses invented records for arithmetic checks. Supply a separate file per population, version and validation protocol. Preserve provenance in `source` and `scope`. Do not mix training data with held-out validation. The file accepts either `reviews`, `energy` or both.

- Independently label cases before comparing them with the detector. `detected` is the tool result and `confirmed` is the ground truth. Include representative negatives and missed findings for recall. Precision is TP/(TP+FP). Recall is TP/(TP+FN) and is withheld for positive detections alone. Repeated case IDs for the same rule and language are rejected.
- `plan` now groups by rule and language. The old manual `confidence` label is called `review_hint`. It no longer determines ranking. Only matched reviewed cases provide `detection_precision`. Without evidence the value is null.
- Compare predictions with a reference meter using identical equipment and time periods. Report signed bias (predicted minus reference), MAE, RMSE and weighted absolute percentage error. Choose `tolerance_percent` in advance. `within_tolerance` counts observations meeting this absolute relative error limit. Windows with zero reference energy remain in absolute errors but have no defined relative hit rate.
- Rates are fractions with counts. Independent observations receive [Wilson 95% intervals](https://www.itl.nist.gov/div898/handbook/prc/section2/prc241.htm). Mark `independent` false for correlated cases to suppress these intervals. The observed rate applies only to the specified population. No aggregate confidence percentage is assigned to code, energy and carbon together.
