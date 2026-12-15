# Dashboard architecture

Publish the client after API readiness and keep older browser tabs compatible during rollout. Generated operations and their OpenAPI input travel in the same revision.

![Proposed release sequence](../docs/images/release.svg)

[Local runbook](../LOCAL_SETUP.md) · [Deployment instructions](../DEPLOYMENT_INSTRUCTIONS.md)

The browser loads a static Vite build from nginx. Vue Router checks session state before protected navigation. Pinia owns identity, overview, selected details and sample data. TanStack Vue Query owns independently refreshed resources. Client calls use the [provider schema](openapi/ecoscan-api.draft.yaml). The API export script refreshes this copy. Run the consumer and schema tests together after changing payloads.

| Concern | Location and behavior |
|---|---|
| Runtime configuration | `src/config/env.ts` uses runtime values before build defaults. Unknown explicit modes select the API path. |
| Identity | `src/stores/telemetry.ts` discards legacy local-storage sessions and coalesces concurrent refresh attempts. Access tokens stay in memory. Only the API can read the HttpOnly refresh cookie. |
| Permissions | `canManageTeams` allows team leads and organization or platform administrators into the editor. The route guard redirects read-only users to Teams. The API enforces each write independently. |
| Navigation | Registration and login use a shared local-path validator for the return destination. The user menu supports arrow keys, Home, End and Escape. Pagination announces changes to assistive technology. |
| Networking | `src/api/client.ts` applies timeouts, credentialed fetch and one refresh attempt. Browser traffic normally uses the same HTTPS origin. |
| Directory | API mode requests bounded pages from Rust using search, gate, ordering and offset. Team editing obtains all pages of that team before enabling replacement writes. |
| Data access | The operation map in `src/api/operations.ts` is derived from OpenAPI. `src/api/queries.ts` scopes reads by user, tenant and parameters. `src/features/command.ts` coordinates mutations and targeted invalidation. |
| Evidence | Review state uses mutable finding IDs and optimistic revisions. Recorded scan evidence is selected by scan UUID and uses independent pagination. |
| Reporting | Browser reports project only approved columns, neutralize formula prefixes and label partial exports. |
| Navigation | The workspace dialog exposes search, preferences and saved links. Automatic refresh pauses when the page is hidden. |
| History | `MultiMetricTrendsChart.vue` uses server dates and the last observation per UTC day. Empty and one-day series have explicit status text. |
| Accessibility | Skip navigation, semantic controls, dialog keyboard containment and focus restoration work alongside an optional high-contrast preference. Chromium and automated axe checks cover representative pages. |
| Sample data | `src/data/mockTelemetry.ts` builds the standalone organization, sample impact and trends. The live error state offers a retry. |

The [Pact consumer](tests/pact/ecoscan-api.pact.spec.ts) uses an example bearer value for protected requests. It covers pagination, typed errors, session rotation and logout alongside dashboard reads and writes. The live browser suite uses the real API for persistence. Its outage and repeated-cursor scenarios intercept only the affected requests and verify recovery or a bounded failure. The mobile case uses a 390 × 844 Chromium viewport.

For Podman or Kubernetes, deploy the integrated image with the API service named `ecoscan-api` on port 8443. Mount only the web leaf keypair and public CA. The proxy verifies the API certificate and uses the container resolver to refresh Podman service addresses. In Kubernetes the Service has a stable virtual address. The public CA needs to trust the service certificates used for the proxy and probes.

Use the [measurement contract](../ARCHITECTURE.md) for reporting boundaries and the [test results](../tests/RESULTS.md) for observed coverage. Automated axe checks cannot establish end-to-end accessibility conformance.

## Interpreting scan results

The dashboard receives full repository submissions. A staged or affected scan stays local. A finding path beginning with `file-` can be a CLI privacy label. Treat it as display text. Modeled annual savings are scenarios. Standalone demo data remains separate from integrated API responses.

## Coverage data

The authenticated store loads coverage alongside the overview. Coverage is an independent optional request and is cleared on logout or failed hydration. The view renders a named native progress element using scanned and total counts. A pending gate can still count as scanned in API mode. The mock path treats a missing grade as unscanned. Contract tests check the provider response and browser tests exercise missing coverage without introducing sample values.

## Data path

```text
Vue Router → feature screen → scoped query or command → operation map
                                   │                         │
                                   │                         └─ HTTPS → nginx → Rust → PostgreSQL
                                   └─ standalone fixtures and in-memory changes
```

See [query boundaries](docs/architecture-decisions/001-query-boundaries.md), [API contracts](API_INTEGRATION.md), [browser test plan](TESTING.md) and [runtime hardening](DEPLOYMENT.md). The CLI catalog is generated at source update time with `scripts/catalog.py`. No CLI executable runs inside the browser.

## Static hosting

On Pages, the [edge entry point](cloudflare/edge.mjs) forwards only versioned API and health requests. Static files and client routes bypass the function. The server-side origin token is independent of session and scan credentials. Authentication uses a host-only refresh cookie. The gateway allows only that cookie on authentication paths, rejects cross-origin browser requests and upstream redirects, and disables API caching. The [package script](scripts/pages.mjs) embeds only public origins and a release identifier.

## Evidence and account state

The scan comparison loads both cursor chains on demand, up to the ingestion limit of 10,000 occurrences per scan. It stops on incomplete evidence and cancels stale reads when selection changes. Groups use rule and fingerprint. Counts retain duplicate occurrences and display both sets of locations. GitHub links require an owner/repository name and commit identifier.

Measurement comparisons require successive windows and matching repository, boundary, energy source and intensity source. The UI adds absolute energy uncertainties after normalization. Carbon figures use the supplied intensity and embodied allocation. Administrator-issued codes stay in component memory. API mode hides demo Google controls. The user redeems a recovery code on the sign-in form and signs in again.
