# EcoScan dashboard

Use the dashboard to find a repository that needs attention, assign a finding and check the next scan. Start in `dashboard/`. The [guided tour](docs/user-guide.md) follows `acme/payment-gateway` and explains the numbers on screen.

![The standard sample organization has 28 teams, 61 repositories and a separate panel for critical issues.](../docs/images/overview.png)

| Choose | Standalone demo | Integrated workspace |
|---|---|---|
| Start from this directory | `./install.sh up` | `../install.sh up` **resets the local database** |
| First page | Sign in with `admin` in **Work Email** and `password` in **Password** | Register or sign in to the configured organization |
| Data | Generated in the browser. The default Stitch profile has 32 teams and 69 repositories. | PostgreSQL through the authenticated API. A clean installation starts empty. |
| Good first task | Filter Repositories by Rust and read the payment gateway's gate | Publish a fixture with the [local runbook](../LOCAL_SETUP.md) and open **Scans → history** |
| Stop | `./install.sh down` | `../install.sh down` |

Both local profiles use [localhost:8443](https://localhost:8443). Run one at a time. A failed live request displays an error or removes an optional panel. It never starts the demo generator.

## Workspace

The rule catalog contains **334 entries and 307 distinct IDs**. Sign-in and registration retain the supplied Stitch copy. After editing the [CLI rulebook](../ecoscan-cli/RULEBOOK.md) or [native examples](../ecoscan-cli/rules/native.inc), run `npm run generate:catalog` from this directory and compare the totals with `../ecoscan-cli/target/release/ecoscan rules verify` from a fresh CLI build.

The dashboard navigation covers Overview, Leaderboard, Teams and Repositories. Other workspace pages such as `/findings` retain **Menu & search** and Ctrl+K / Command+K. Live directories load one sorted page. Open Findings for cross-repository reviews and Scans for immutable evidence, branches, comparisons, freshness and recent jobs. Sustainability shows SCI inputs, regional scenarios, budgets and measurements. Governance, Administration and Reports expose role-appropriate actions.

- [User guide](docs/user-guide.md) · [Administration](docs/administration.md) · [Sustainability methodology](docs/sustainability-methodology.md)
- [Design system](DESIGN_SYSTEM.md) · [Component library](docs/component-library.md) · [Accessibility](ACCESSIBILITY.md)
- [API integration](API_INTEGRATION.md) · [Mock profiles](MOCK_DATA.md) · [Performance](PERFORMANCE.md)
- [Security](SECURITY.md) · [Deployment](DEPLOYMENT.md) · [Testing plan](TESTING.md)

See the [dated test record](../tests/RESULTS.md) for completed checks and their environment. The [testing guide](TESTING.md) explains how to reproduce them and which browser and visual checks still require review.

## Run

- Run `./install.sh up` from this directory for the Podman demo at [https://localhost:8443](https://localhost:8443). Run `./install.sh down` to remove it.
- Run `../install.sh up` for the integrated stack. This deliberately resets the local database. Register in `acme` and send a scan or use `../install.sh e2e` to start fresh with the bundled fixture.
- Trust the local test CA only on the test machine. Use an up-to-date browser that supports TLS 1.3 with X25519MLKEM768.

For 25 teams and 50 repositories use `VITE_MOCK_PROFILE=demo ./install.sh up`. The other standalone profiles are empty, small, standard, enterprise and stress.

Standalone sign-in is a browser-only demo. The tab remembers the session across reloads until sign-out. Use API mode to protect real data. The API view omits sample savings equivalents and KPI change animations. A history chart needs observations on two or more dates.

## Configuration

nginx writes `/env-config.js` at startup. Use `VITE_DATA_MODE=mock` for sample data or `api` and `VITE_API_BASE_URL=/` for the same-origin proxy. Use `VITE_API_TIMEOUT_MS` to set the client timeout. `VITE_ENABLE_MOCK_FALLBACK` is ignored by the live store. Keep credentials out of frontend configuration. The API handles CORS on proxied requests.

## Verification

Use Node 26 and npm for developer checks. Run `npm ci`, `npm run build`, `npm run test:unit` and `npm run test:pact`. Browser and component suites use Podman Chromium.

```sh
npm run podman:test:mock
npm run podman:test:ct
# Against the running local full stack
npm run podman:test:api
```

The [integrated suite](playwright/e2e/integrated.spec.ts) covers registration, refresh cookie loss, failed and successful login, logout, read-only team navigation, recovery after an outage and bounded initial directory requests. It submits a real scan, opens the repository and verifies the persisted rule and gate after reload. Run it only on a disposable stack.

The [standalone suite](playwright/e2e/dashboard.spec.ts) checks score ordering, mobile navigation, empty searches, password visibility, return paths and keyboard focus through the methodology dialog. Component tests cover menu navigation, pagination with 10,000 records, charts and dialogs. Set `ECOSCAN_ORG` for a custom local organization. Consumer interactions are under `pacts/`. The [API contract runner](../ecoscan-api/scripts/fuzz-schemathesis.sh) checks them against the exported schema. See [architecture](ARCHITECTURE.md).

## Scan the dashboard

From the dashboard directory, run `../ecoscan-cli/target/release/ecoscan scan src --coverage --policy-pack frontend --no-history`. Vue component findings point to the original file and line. `ecoscan plan src` groups review work. Use the [CLI guide](../ecoscan-cli/README.md) to review or publish metadata.

## Coverage

The overview shows repositories with an observed default-branch scan, total tracked repositories and the count still waiting. API mode reads `GET /api/v1/repositories/coverage`. If that request fails the panel is omitted. The standalone [store](src/stores/telemetry.ts) counts repositories whose grade differs from `N/A`. The panel supports an empty organization and has a named progress indicator. See [component tests](playwright/ct/ScanCoverage.spec.ts).

## Publishing

Use the [Pages release process](DEPLOYMENT.md) for the hosted frontend. A production Pages bundle routes API requests through the same hostname and keeps the origin credential in a Pages secret. Podman uses nginx for that role.

## Workflows that require a matching API

Use a server with migration 010 and the matching [OpenAPI contract](openapi/ecoscan-api.draft.yaml). In Administration, verify a recipient before issuing an invitation or recovery code. In Governance, expand a catalog entry to include it in a draft, save the pack and download it for CLI testing. Scans labels each receipt by scope and promotion. Set a baseline and choose a compatible receipt to compare every occurrence. In Sustainability, select the repository before recording a measurement. Compare two complete windows separately from the modeled annual budget.
