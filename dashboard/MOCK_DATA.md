# Standalone mock profiles

Set `VITE_MOCK_PROFILE` before running the dashboard installer. For example, `VITE_MOCK_PROFILE=demo ./install.sh up` selects the 25-team demonstration. The mock badge identifies simulated telemetry. A direct refresh resets in-memory changes.

| Profile | Teams | Repositories |
|---|---:|---:|
| empty | 0 | 0 |
| small | 5 | 10 |
| demo | 25 | 50 |
| standard (default) | 28 | 61 |
| enterprise | 1,000 | 10,000 |
| stress | 2,000 | 25,000 |

The standard dataset preserves existing Stitch examples. Larger datasets reuse templates, allocate summary records in browser memory and include a team with no repositories, pending gates, missing measurements and a repository with 2,500 findings. Generated timestamps are illustrative. These profiles are intended for interaction and rendering work. The live API has its own pagination and persistence behavior.

Live API mode never selects a mock profile after a failed request. An empty organization has an explicit onboarding state. The empty profile can be used to design that flow independently.
