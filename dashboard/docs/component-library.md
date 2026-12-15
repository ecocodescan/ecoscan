# Component library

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
