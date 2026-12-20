# Component library

![Repository detail combines global navigation, a breadcrumb, a hero banner, metric cards and a policy panel.](../../docs/images/repository.png)

On the sample repository page, follow the layout from [AppShell](../src/components/AppShell.vue) through the [breadcrumb](../src/components/BreadcrumbBar.vue), [hero](../src/components/HeroBanner.vue) and [metric card](../src/components/KpiCard.vue). The page chooses the repository and supplies the numbers. Shared components handle presentation and interaction.

| Component | Responsibility |
|---|---|
| AppShell and Workspace | Skip navigation, account actions, search, preferences and refresh |
| BaseModal | Dialog labeling, keyboard containment, Escape and focus return |
| QueryState | Loading, local error with retry and empty results |
| CursorButtons | Previous and next actions with disabled boundary states |
| DirectoryView | Server-backed filters, sorting, table columns and mobile cards |
| KpiCard and ScanCoverage | Unit-aware readings and named progress |
| MultiMetricTrendsChart | Historical observations and period controls |
| ScanEvidence | Single-scan comparison and paginated evidence |
| Targets and Scenario | Budget usage and independent scenario calculations |
| Catalog | Paginated CLI documentation and available examples |
| RouteBoundary | Local fallback for rendering failures |

Keep business rules out of shared presentational components. Use the typed client for every protected read and write. Keep private tokens and one-time values out of component snapshots.

## Assemble a paged panel

Follow [Scans](../src/views/ScansView.vue) for a route that has multiple independently loaded panels. Keep the selected entity and its query arguments together. A new panel should not require loading unrelated tabs.

1. Use [usePages](../src/features/pages.ts) for a continuation-based list. Pass the operation, current filters, fixture provider and an enabled condition. Scan history opts into cursor mode. Finding history uses `after`.
2. Bind [QueryState](../src/components/QueryState.vue) to the request's busy, error and empty states. It shows an alert and **Retry** for an error, then gives loading precedence over the empty message. Retry only the affected resource.
3. Bind [CursorButtons](../src/components/CursorButtons.vue) to the available positions and the back and forward handlers. Change a filter after paging to test history reset.
4. For review details, pass [BaseModal](../src/components/BaseModal.vue) an `open` value and `titleId` matching the visible heading. Handle `close` by clearing selection. Check focus on open, reverse Tab, Escape and focus return.

## Test the meaning of the data

[ScanCoverage](../src/components/ScanCoverage.vue) is a useful small example. With zero tracked repositories it displays onboarding text. With ten tracked and zero scanned, the named progress bar should show zero of ten. With ten scanned it should show full coverage, even when some gates fail. A failed optional request belongs to the parent view. See the [component test](../playwright/ct/ScanCoverage.spec.ts) and [design review](../DESIGN_SYSTEM.md).
