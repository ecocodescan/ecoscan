# API integration

The Rust service owns the [OpenAPI document](../ecoscan-api/openapi/ecoscan-api.yaml). The [consumer copy](openapi/ecoscan-api.draft.yaml) drives the operation names, verbs and path templates in `src/api/operations.ts`. Run `npm run generate:api` after syncing. The generated operation union guards endpoint selection. Domain response types and feature projections are defined separately in TypeScript. The client does not perform complete runtime OpenAPI validation.

| Workflow | Operations |
|---|---|
| Initial overview | getOverview, repositoryCoverage, getLeaderboard, targetProgress |
| Directories | listTeams, listRepositories, getTeamDetail, getRepositoryDetail |
| Reviews | listFindings, findingDetail, reviewFinding, findingHistory |
| Scan investigation | listScans, repositoryBranches, scanFindings, scanComparison, scanSci |
| Operations | repositoryHealth, staleRepositories, unscannedRepositories, recentJobs, jobStatus |
| Sustainability | recordMeasurement, listMeasurements, compareCarbon, carbonRegions, getTarget, saveTarget |
| Governance | effectivePolicy, savePolicy, getRules, saveRules, challenge |
| Account access | manageAccount, recoverPassword |
| Administration | listSessions, revokeSession, listApiKeys, createApiKey, rotateKey, revokeKey, listAuditEvents |

Team, repository and leaderboard responses include `total` and `totals` for the full filtered result. The dashboard keeps the unfiltered totals for the summary cards while the table uses the filtered count. For directories larger than 100 entries, the API handles filtering and sorting across pages. Use `offset` for alternate orderings.

| Directory column | Ascending `sort` | Descending `sort` |
|---|---|---|
| Eco-Score | `scoreasc` | `score` (default) |
| Name | `name` | — |
| Energy waste | `waste` | `wastedesc` |
| Issues | `issuesasc` | `issues` |
| CO2 emissions | `carbonasc` | `carbondesc` |
| Members per team | `membersasc` | `membersdesc` |
| Repositories per team | `reposasc` | `reposdesc` |
| CO2 saved per team | `savedasc` | `saveddesc` |

The API compares compatible scans of the same repository to estimate savings. A missing savings value means no comparable baseline was available. Zero means the comparison showed no savings. The dashboard displays missing measurements as a dash and plots a single observation as a point.

Scan history uses `nextCursor`. Fleet collections use `nextAfter`. The findings API accepts repository, severity, status, assignee and text filters. A review sends the revision read from the list. A conflict requires reopening the latest record.

Remote writes use the authenticated client and invalidate affected query keys. Only session refresh can trigger an automatic replay. Reports and review history never include API-key secrets. The operational contract contains 60 operations including account management and recovery. Regenerate and compare the files before releasing.
