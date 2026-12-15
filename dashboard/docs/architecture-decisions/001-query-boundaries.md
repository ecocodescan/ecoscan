# 001 · Separate server resources from session state

The overview previously followed every team and repository cursor during sign-in. The application now restores the session first and requests the active route's data.

Use Vue Query for independently cached reads and Pinia for identity, preferences, selected detail and mock records. Use the operation map as the source of request verbs and paths. Store filter parameters in directory URLs. Preserve complete team details during editing to avoid submitting a subset of ownership records.

Directory offset pages support links into a sorted list. The trade-off is possible movement between pages while new scans arrive. Evidence and history views use continuation tokens. Exported reports are bounded and explicitly identify partial results.
