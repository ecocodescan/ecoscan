# Reading sustainability metrics

The functional unit for the displayed SCI calculation is 1,000 requests. For a shared boundary and time interval, operational emissions in grams are energy in kWh multiplied by intensity in g CO₂e/kWh. Add allocated embodied emissions in grams and divide by requests / 1,000.

`SCI = (E × I + M) × 1000 / requests`

The API supplies the selected scan's model, methodology version and provenance where available. Measured samples retain their own measurement boundaries and intensity sources. An unmodeled scan may report a direct SCI. Missing evidence must remain visible. A modeled result does not establish a real-world saving.

The organization rollup uses the modeled subset and normalized request volume. Team changes compare available daily observations. Model coverage, team membership and workload can change during a period. A leaderboard reduction is an observed change in reported values. Establish a comparable baseline and verify measurement boundaries before attributing a change to an engineering intervention.

See the [platform measurement contract](../../ARCHITECTURE.md) and [CLI calculation guide](../../ecoscan-cli/ARCHITECTURE.md).
