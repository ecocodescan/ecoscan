# Dashboard architecture

The browser separates a signed-in session from the resources a page happens to need. This keeps login independent of the number of repositories. A user can open one scan without downloading the fleet.

![A Vue route obtains identity from Pinia, reads a scoped query and calls the typed HTTP client. Fixtures are used only in mock mode.](../docs/images/queries.svg)

[Dashboard guide](README.md) · [Query decision](docs/architecture-decisions/001-query-boundaries.md) · [API contract](API_INTEGRATION.md) · [Deployment](DEPLOYMENT.md)

## Follow a finding review

1. [Vue Router](src/router/index.ts) chooses `/findings`. The [telemetry store](src/stores/telemetry.ts) provides the active organization, identity and authenticated client.
2. The [view](src/views/FindingsView.vue) supplies filters. [usePages](src/features/pages.ts) requests 25 records at a time. Changing the operation or filters clears the page positions. A repeated continuation produces an error instead of an endless traversal.
3. [useResource](src/api/queries.ts) keys a live request by organization, email, operation and parameters. It passes the cancellation signal into the [client](src/api/client.ts). In mock mode the view supplies records directly.
4. Selecting a rule opens independent detail and history reads. **Save review** sends the finding ID and revision with the requested edit. On success, the view invalidates list, detail, history and summary queries. The immutable evidence for a scan remains valid.
5. A 409 response keeps the conflict visible and refreshes the list. Reopening picks up the newest revision. Replaying the old edit automatically could overwrite another reviewer's decision.

## Ownership by layer

The browser loads a static Vite build from nginx or Pages. Vue Router checks session state before protected navigation. Pinia owns identity, overview, selected details and sample data. TanStack Vue Query owns independently refreshed resources. Client calls use the [provider schema](openapi/ecoscan-api.draft.yaml). The API export script refreshes this copy. Run the consumer and schema tests together after changing payloads.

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

## Why two comparisons can disagree

The provider computes a delta when the receipt arrives. Its predecessor uses the same branch, scope, rule digest and methodology. A person can choose a different baseline in [Scans](src/views/ScansView.vue). The UI checks repository, scope, digest and methodology. Keep branch selection intentional.

For example, baseline fingerprints `A, A, B` and candidate `A, B, C` have equal total counts. [Grouping by rule and fingerprint](src/features/scans/occurrences.ts) yields two persisting occurrences, one resolved and one added. A simple subtraction of totals would hide both changes. [Occurrences](src/features/scans/Occurrences.vue) loads the evidence in API mode. The fixture comparison displays summary values.

See [query boundaries](docs/architecture-decisions/001-query-boundaries.md), [API contracts](API_INTEGRATION.md), [browser test plan](TESTING.md) and [runtime hardening](DEPLOYMENT.md). The CLI catalog is generated at source update time with `scripts/catalog.py`. No CLI executable runs inside the browser.

## Static hosting

On Pages, the [edge entry point](cloudflare/edge.mjs) forwards only versioned API and health requests. Static files and client routes bypass the function. The server-side origin token is independent of session and scan credentials. Authentication uses a host-only refresh cookie. The gateway allows only that cookie on authentication paths, rejects cross-origin browser requests and upstream redirects, and disables API caching. The [package script](scripts/pages.mjs) embeds only public origins and a release identifier.

## Evidence and account state

When the user selects **Compare occurrences**, the view reads up to 50 pages of 200 records per scan. This matches the ingestion limit of 10,000 occurrences. It requires a final page without a continuation and a row count matching the receipt. It stops on incomplete evidence and cancels stale reads when selection changes. Groups use rule and fingerprint. Counts retain duplicate occurrences and display both sets of locations. GitHub links require an owner/repository name and commit identifier.

Measurement comparisons require successive windows and matching repository, boundary, energy source and intensity source. The UI adds absolute energy uncertainties after normalization. Carbon figures use the supplied intensity and embodied allocation. Administrator-issued codes stay in component memory. API mode hides demo Google controls. The user redeems a recovery code on the sign-in form and signs in again.
