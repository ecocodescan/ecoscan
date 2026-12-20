# Reading sustainability metrics

Start with **Scans → history → Explore SCI**. Record the repository, scan UUID, observation time and methodology. Then decide which question the data can answer.

| Reading | Useful question | Limit |
|---|---|---|
| Annual scan model | What would this workload emit under the selected assumptions? | Traffic, deployment profile and intensity are inputs. |
| Regional scenario | How would changing one assumption affect the estimate? | A hypothetical change has no measured outcome yet. |
| Measured window | How much electricity was attributed to the observed workload? | Carbon still uses an intensity source and embodied allocation. |

## Reproduce a rate

![Two kWh at 100 grams per kWh plus 20 grams embodied over 2,000 requests yields an SCI of 110.](../../docs/images/sci.svg)

The functional unit for the displayed SCI calculation is 1,000 requests. For a shared boundary and time interval, operational emissions in grams are energy in kWh multiplied by intensity in g CO₂e/kWh. Add allocated embodied emissions in grams and divide by requests / 1,000.

`SCI = (E × I + M) × 1000 / requests`

The API supplies the selected scan's model, methodology version and provenance where available. Measured samples retain their own measurement boundaries and intensity sources. An unmodeled scan may report a direct SCI. Missing evidence must remain visible. A modeled result does not establish a real-world saving.

The organization rollup uses the modeled subset and normalized request volume. Team changes compare available daily observations. Model coverage, team membership and workload can change during a period. A leaderboard reduction is an observed change in reported values. Establish a comparable baseline and verify measurement boundaries before attributing a change to an engineering intervention.

See the [platform measurement contract](../../ARCHITECTURE.md) and [CLI calculation guide](../../ecoscan-cli/ARCHITECTURE.md).

## Compare two measured windows

In API mode, choose an existing repository in **SCI Explorer** and expand **Record a measured window** with a permitted account. The form uses local times and serializes them as UTC. Supply a system boundary, energy source, grid source and absolute uncertainty in kWh. Use the same names for both windows. The following example assumes the same service and meter in successive one-hour windows.

| Input or result | Baseline | Candidate |
|---|---:|---:|
| Requests | 2,000 | 3,000 |
| Energy | 2.00 ± 0.10 kWh | 2.40 ± 0.12 kWh |
| Grid intensity | 100 g CO₂e/kWh | 100 g CO₂e/kWh |
| Allocated embodied emissions | 20 g | 30 g |
| Total emissions | 220 g | 270 g |
| Energy per 1,000 requests | 1.00 kWh | 0.80 kWh |
| SCI per 1,000 requests | 110 g CO₂e | 90 g CO₂e |

Select **Use as baseline** and **Use as candidate**. The service used more total electricity while serving 50% more requests. Electricity per thousand fell by 0.20 kWh. The [comparison function](../src/features/impact/measurements.ts) adds normalized absolute errors, giving ±(0.10 / 2 + 0.12 / 3) = ±0.09 kWh. The calculated carbon reduction is 20 g per thousand. That error interval covers energy only.

The [scenario calculator](../src/features/impact/sci.ts) presents a change as candidate minus baseline. The measured-window panel presents a reduction as baseline minus candidate. For the numbers above, a scenario change of −20 and a measured carbon reduction of +20 both describe a fall in intensity of 20 g per thousand.

A missing comparison can mean the dates overlap, the earlier window was selected second, a source differs or uncertainty was omitted. Negative reductions indicate an increase. Check request mix, caching, autoscaling and unrelated changes before attributing the difference to a fix.

## Read a fleet number

For two independent modeled workloads with 1,000 requests at 100 g per thousand and 9,000 at 20 g per thousand, combined emissions are 100 + 180 = 280 g. Divide by ten thousand-request units for **28 g per thousand**. A simple mean would give 60 and overstate the smaller workload's contribution. Check which repositories have a denominator before comparing periods.
