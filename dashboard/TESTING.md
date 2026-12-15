# Validation plan

**Pending execution.** The implementation pass added test source without running builds, tests, browsers, benchmarks, audits or container deployments. Historical results in the parent project describe an earlier revision.

## Order for a future validation pass

1. Refresh the provider export with `../ecoscan-api/scripts/export-oas.sh`. Inspect the differences against both checked-in specs. Run `npm ci`, `npm run generate:api`, `npm run generate:catalog` and inspect any changed metadata.
2. Run `npm run test:operations`, `npm run build`, `npm run test:budget`, `npm run test:unit` and `npm run test:pact`. Run the API contract and unit tests in the Rust project.
3. Use `npm run podman:test:ct` for component interactions and `npm run podman:test:mock` for standalone E2E including accessibility checks.
4. Use `npm run podman:test:enterprise` for the 10,000 repository fixture. Use `npm run podman:test:visual` to create or compare screenshots. Inspect and approve the first reference images before relying on regression comparisons.
5. Use `npm run podman:test:browsers` for the optional browser matrix. Its isolated mock network permits ephemeral certificate trust for browser engines without Chromium pinning. The primary browser suite retains certificate pinning. Engine support for the required hybrid TLS group needs confirmation.
6. On an already running disposable stack, use `npm run podman:test:api`. These tests register accounts, submit scans and update findings. The root installer deliberately resets its database. Use the API Schemathesis runner and the provider Pact checker against disposable data only.
7. Run the [performance plan](PERFORMANCE.md), [accessibility review](ACCESSIBILITY.md) and image checks described in [deployment](DEPLOYMENT.md). Record actual results, tool versions and fixture sizes separately.

Coverage includes directory request bounds, scan evidence and comparisons, review revisions, demo data isolation, profile sizes, SCI arithmetic, export quoting, keyboard shortcuts, catalog filtering and secret dismissal. Review role combinations and tenant isolation with real sessions. The Pact file is an output of the deferred consumer tests.
