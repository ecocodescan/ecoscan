# Dashboard performance targets

These are engineering targets. The [historical API workloads](../tests/RESULTS.md) measure different paths from the browser interactions below.

| Signal | Target |
|---|---|
| Fleet | 1,000 teams, 10,000 repositories, up to 100,000 incoming scans per day |
| Overview | Two core reads, plus ranked leaders and target progress when applicable |
| Directory | One server page of 25, 50 or 100 rows per request |
| Search | 300 ms debounce on directory and global text search |
| Query freshness | 30 seconds, inactive cache retention of two minutes |
| Browser report | At most 10,000 rows from pages of 200 |
| Initial scripts | 250 KiB gzip budget for entry scripts and module preloads |
| LCP, INP and CLS | At most 2.5 s, 200 ms and 0.1 at the 75th percentile |

Keep read latency separate from ingestion throughput. Use the enterprise and stress profiles for layout and interaction work. Then use real PostgreSQL data and record browser network transfer, cache hits, main-thread blocking, peak memory, request cancellations, database CPU and API latency at p50, p95 and p99. Exercise cold start, repeat navigation, concurrent users, partial outages and delayed rollups.

Offset pagination supports shareable arbitrary directory pages. For continuous feeds prefer provider cursors. Team detail and team editing still fetch every repository for that team. The browser report is a bounded client-side read across pages and provides no transactional snapshot. Move larger or scheduled reports into a durable backend job with tenant isolation and retention policy.

## Separate page speed from write throughput

![Historical API write timings across different payload sizes. These are client acknowledgements, separate from browser render time.](../docs/images/latency.svg)

For example, the first local profile had a 20 ms write p95. That measurement ends at acknowledgement. A user waiting for a new team total may also encounter the rollup interval, a cached overview and the time to paint the result. Record the receipt time, the first updated API response and the first visible change separately. The [underlying workload table](../tests/RESULTS.md#mixed-read-and-write-workload-on-14-december) gives the worker and read counts.

## Measure the same journey twice

1. From `dashboard/` run `npm run build` then `npm run test:budget`. The [budget check](scripts/bundle-budget.mjs) sums gzip sizes of distinct JavaScript assets referenced by the entry HTML. Lazy routes, images and fonts require a separate network trace.
2. Start with a fresh browser profile. Record navigation to Overview, then Repositories. Separate session restoration, overview, coverage and optional leader or target reads. Watch for an unexpected walk of every directory page.
3. On a large live directory, request 25 rows, then 100. Search quickly, let the debounce interval expire and switch sort order. Verify the first page uses the latest filter. Compare bytes and latency for each request.
4. Return to a previously opened resource within 30 seconds. Repeat after the freshness window and after two minutes without an active observer. The [cache settings](src/api/cache.ts) disable focus refetch. A stale result need not trigger a request until an appropriate event occurs.
5. Open a team with many repositories and compare two dense scans. Measure these deliberate multi-page operations separately from first paint. Close the comparison during loading and check that obsolete requests stop affecting the current selection.

Record commit, profile, browser, device, viewport, network conditions, sample count and percentile method. Use `npm run podman:test:enterprise` for a repeatable fixture check. Use [workspace load tests](../tests/README.md#mixed-load) for concurrent database reads and writes.
