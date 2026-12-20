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

## Follow a paged request

![The client derives each request from the session, operation and arguments.](../docs/images/queries.svg)

For example, `GET /api/v1/findings?repo=acme%2Fpayments&status=active&limit=25` uses the live user session. If the response returns `nextAfter: 72`, retain all filters and append `after=72`. Stop at a null continuation. Changing repository starts a new list. Never derive the next position by adding the page size to an ID.

| Resource | Request position | How the client advances |
|---|---|---|
| Sorted directory | `offset` and `limit` | For page 3 at size 25 request offset 50. |
| Scan history | `cursor` | Copy `nextCursor` verbatim and keep the original filters. |
| Finding reviews and scan occurrences | `after` | Copy `nextAfter`. A repeated position means the traversal is incomplete. |

The [pagination helper](src/features/pages.ts) retains previous positions. The [HTTP client](src/api/client.ts) can refresh once on an eligible 401. A 403 requires different permissions. A 409 during review means the client must read the latest revision. On timeout during a write, confirm what the server persisted before repeating it.

## Change the contract

Run from `dashboard/` after editing the provider. The export and generation commands update checked-in files. Review their diffs alongside any TypeScript projection changes.

```sh
../ecoscan-api/scripts/export-oas.sh
cmp ../ecoscan-api/openapi/ecoscan-api.yaml openapi/ecoscan-api.draft.yaml
npm run generate:api
npm run test:operations
npm run typecheck
npm run test:pact
```

Extend a [consumer interaction](tests/pact/ecoscan-api.pact.spec.ts) for each changed request and a provider test for the response. Run [live verification](../tests/README.md) separately to cover real persistence, cookies and authorization.
