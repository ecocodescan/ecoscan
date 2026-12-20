# 001 · Separate server resources from session state

![The authenticated route and active resource determine what crosses the network.](../../../docs/images/queries.svg)

## Problem

The overview previously followed every team and repository cursor during sign-in. The application now restores the session first and requests the active route's data.

## Decision

Use Vue Query for independently cached reads and Pinia for identity, preferences, selected detail and mock records. Use the operation map as the source of request verbs and paths. Store filter parameters in directory URLs. Preserve complete team details during editing to avoid submitting a subset of ownership records.

Directory offset pages support links into a sorted list. The trade-off is possible movement between pages while new scans arrive. Evidence and history views use continuation tokens. Exported reports are bounded and explicitly identify partial results.

## How to classify a new field

| Question | Owner | Example |
|---|---|---|
| Does it identify the active user or selected workspace? | [Pinia store](../../src/stores/telemetry.ts) | Current organization and session |
| Should another authorized user be able to open this filtered page? | Router query | Repository search, sort and page |
| Can the server refresh this result independently? | [Resource query](../../src/api/queries.ts) | Finding detail or history |
| Should it disappear when the dialog closes? | Local component state | Draft comment or a newly issued code |

## Consequences and checks

A live cache key includes organization, email, operation and parameters. A filter change produces a different key and resets page positions. Reads can become stale after 30 seconds. The [cache](../../src/api/cache.ts) drops inactive queries after two minutes and disables automatic retries and focus refetch. Mutations must invalidate the affected operations explicitly.

To test this decision, sign in to a large organization and count directory requests before opening a directory. Change filters while on page two, then switch users. Check that the new list starts at the first page and no prior user's results appear. For team replacement, interrupt a later repository page and verify the editor cannot submit a truncated list.
