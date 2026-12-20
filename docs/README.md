# EcoScan documentation

Start with the [project overview](../README.md). Follow a row below for a specific task. Commands in the workspace guides use the repository root. Component guides name their own working directory.

![EcoScan field guide. From a local code review to team sustainability reporting.](images/ecoscan.svg)

| I want to… | Start here | Continue with |
|---|---|---|
| Try EcoScan without a server | [Run the CLI](../ecoscan-cli/README.md) | [Interpret a rule](../ecoscan-cli/RULEBOOK.md) · [Understand scoring and caching](../ecoscan-cli/ARCHITECTURE.md) |
| Run a local stack | [Local setup](../LOCAL_SETUP.md) | [Platform architecture](../ARCHITECTURE.md) |
| Explore the interface | [Dashboard](../dashboard/README.md) | [Sample datasets](../dashboard/MOCK_DATA.md) · [User walkthrough](../dashboard/docs/user-guide.md) |
| Evaluate a change | [SCI and measurements](../dashboard/docs/sustainability-methodology.md) | [Policies and accounts](../dashboard/docs/administration.md) |
| Build an API client | [API guide](../ecoscan-api/README.md) | [API internals](../ecoscan-api/ARCHITECTURE.md) · [Browser integration](../dashboard/API_INTEGRATION.md) |
| Change a view | [Frontend architecture](../dashboard/ARCHITECTURE.md) | [Query boundaries](../dashboard/docs/architecture-decisions/001-query-boundaries.md) · [Components](../dashboard/docs/component-library.md) |
| Review the interface | [Design system](../dashboard/DESIGN_SYSTEM.md) | [Accessibility](../dashboard/ACCESSIBILITY.md) · [Performance](../dashboard/PERFORMANCE.md) · [Security](../dashboard/SECURITY.md) |
| Change the database | [Migration sequence](../ecoscan-liquibase/README.md) | [Database operations](../ecoscan-liquibase/ARCHITECTURE.md) |
| Debug a container | [Web server](../dashboard/containers/README.md) | [API network](../ecoscan-api/containers/README.md) · [Migration network](../ecoscan-liquibase/containers/README.md) |
| Test a release | [Workspace checks](../tests/README.md) | [Browser checks](../dashboard/TESTING.md) · [Results by date](../tests/RESULTS.md) |
| Choose where to deploy | [API profiles](../ecoscan-api/deploy/README.md) | [Dashboard packaging](../dashboard/DEPLOYMENT.md) |
| Verify the cloud deployment | [TLS and release security](../deploy/cloud/SECURITY.md) | [Certificate checks](../deploy/cloud/SECURITY.md#repeat-the-checks) · [Infisical sync and recovery](../deploy/cloud/INFISICAL.md) |
| Operate a deployment | [Managed pilot](../DEPLOYMENT_INSTRUCTIONS.md) or [Kubernetes](../deploy/kubernetes/README.md) | [Reports, inventory and backups](../operations/README.md) |

## Diagnose by symptom

| What you see | Where to look first |
|---|---|
| My local preview has findings but Scans is empty | Preview never sends data. Check [delivery options](../ecoscan-cli/README.md#metadata-delivery-and-recovery). |
| I got a job ID but no score | Look up the job, then read the [promotion example](../ARCHITECTURE.md#which-scan-changes-the-score). |
| I can see a finding in an old scan after resolving it | [Review history and scan evidence](../dashboard/docs/user-guide.md) have different lifetimes. |
| The dashboard loads but the API does not | Trace [the hosting path](../dashboard/DEPLOYMENT.md) and check readiness separately from static files. |
| A metric improved but the annual total increased | Compare request volumes and [normalize the same boundary](../dashboard/docs/sustainability-methodology.md). |
