# Validate the dashboard

Use Node 26 and npm in `dashboard/`. Browser suites use Podman. See [dated results](../tests/RESULTS.md) for prior runs and their environment. Rerun affected checks on each change.

![Source, persistence, HTTP, browser and load checks answer different questions.](../docs/images/verification.svg)

## Choose a starting suite

| Change | Fast check | Follow-up |
|---|---|---|
| Button, dialog or progress bar | `npm run podman:test:ct` | Keyboard and zoom review in the containing page |
| Filtering or navigation | `npm run podman:test:mock` | `npm run podman:test:enterprise` for large directories |
| Operation or response | `npm run test:operations` and `npm run test:pact` | Check the generated Pact against the running provider |
| Session, role or write | `npm run test:unit` | `npm run podman:test:api` on a disposable stack |
| Packaging or routing | `node --test cloudflare/edge.test.mjs` | Build, check the bundle budget and verify public routing in staging |

## Full validation order

1. Refresh the provider export with `../ecoscan-api/scripts/export-oas.sh`. Inspect the differences against both checked-in specs. Run `npm ci`, `npm run generate:api`, `npm run generate:catalog` and inspect any changed metadata.
2. Run `npm run test:operations`, `npm run build`, `npm run test:budget`, `npm run test:unit` and `npm run test:pact`. Run the API contract and unit tests in the Rust project.
3. Use `npm run podman:test:ct` for component interactions and `npm run podman:test:mock` for standalone E2E including accessibility checks.
4. Use `npm run podman:test:enterprise` for the 10,000 repository fixture. Use `npm run podman:test:visual` to create or compare screenshots. Inspect and approve the first reference images before relying on regression comparisons.
5. Use `npm run podman:test:browsers` for the optional browser matrix. Its isolated mock network permits ephemeral certificate trust for browser engines without Chromium pinning. The primary browser suite retains certificate pinning. Engine support for the required hybrid TLS group needs confirmation.
6. On an already running disposable stack, use `npm run podman:test:api`. These tests register accounts, submit scans and update findings. The root installer deliberately resets its database. Use the API Schemathesis runner and the provider Pact checker against disposable data only.
7. Run the [performance plan](PERFORMANCE.md), [accessibility review](ACCESSIBILITY.md) and image checks described in [deployment](DEPLOYMENT.md). Record actual results, tool versions and fixture sizes separately.

Coverage includes directory request bounds, scan evidence and comparisons, review revisions, demo data isolation, profile sizes, SCI arithmetic, export quoting, keyboard shortcuts, catalog filtering and secret dismissal. Review role combinations and tenant isolation with real sessions. The consumer tests write Pact interactions under `pacts/`. Run the provider check with the current output. If the API browser suite fails before sign-in, inspect the integrated network and web certificate paths in the [browser runner](scripts/test-browser.sh). A working mock suite alone does not verify the live proxy.

Record the revision, profile, suite, pass and failure counts, browser and unresolved issues. Keep screenshots of disposable fixtures separate from real customer records. A newly created visual baseline needs a human review before it can detect regressions.
