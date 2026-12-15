# Dashboard performance targets

These are engineering targets. They have not been measured for this revision.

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
