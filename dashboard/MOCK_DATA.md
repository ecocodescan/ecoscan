# Standalone mock profiles

Set `VITE_MOCK_PROFILE` before running the dashboard installer. For example, `VITE_MOCK_PROFILE=demo ./install.sh up` selects the 25-team demonstration. Sign in with `admin` in **Work Email** and `password` in **Password**. A refresh preserves the tab session and resets in-memory changes.

| Profile | Teams | Repositories |
|---|---:|---:|
| empty | 0 | 0 |
| small | 5 | 10 |
| demo | 25 | 50 |
| stitch (default) | 32 | 69 |
| standard | 28 | 61 |
| enterprise | 1,000 | 10,000 |
| stress | 2,000 | 25,000 |

The Stitch dataset derives totals from the same services on each page. Larger datasets reuse templates, allocate summary records in browser memory and include a team with no repositories, pending gates, missing measurements and a repository with 2,500 findings. Generated timestamps are illustrative. These profiles are intended for interaction and rendering work. The live API has its own pagination and persistence behavior.

Live API mode never selects a mock profile after a failed request. An empty organization has an explicit onboarding state. The empty profile can be used to design that flow independently.

## Reproduce a walkthrough

From `dashboard/`, start the standard profile, then open [the dashboard](https://localhost:8443). Stop the container before switching profiles.

```sh
VITE_MOCK_PROFILE=standard ./install.sh up
# After exploring the sample organization
./install.sh down
```

![The orange mock badge identifies the sample organization used in the user guide.](../docs/images/overview.png)

| Scenario | Profile and check |
|---|---|
| First-day onboarding | Use `empty` and verify that no tracked repositories is distinct from zero percent coverage. |
| Search and navigation | Use `small` for a short list, then `demo` to exercise additional pages. |
| Reproduce the screenshots | Use `standard`, open Repositories and search for `acme/payment-gateway`. Follow the [user guide](docs/user-guide.md). |
| Exercise high counts | Use `enterprise` before `stress`. Record browser memory and interactions separately from page size. |

If the profile did not change, check the selected container and the public `/env-config.js`. Inspect the [runtime configuration](src/config/env.ts) and [fixture generator](src/data/mockTelemetry.ts) before changing the tests. Demo review changes and mocked permissions cannot verify durable writes or authorization.
