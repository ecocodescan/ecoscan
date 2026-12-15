# EcoScan operations

Run the Node scripts with Node 26 from the repository root. Only the pull request summary runs automatically on a pull request. Configure each optional job separately in [the operations workflow](../.github/workflows/operations.yml).

## Weekly sustainability report

Run `node operations/report.mjs` with an HTTPS `ECOSCAN_API_URL` and a short-lived user `ECOSCAN_API_TOKEN`. A scheduled job can instead use `REPORT_EMAIL` and `REPORT_PASSWORD` for a dedicated account. Prefer a viewer. Jobs are visible according to that account's permissions. Only administrators can see other users' jobs. An ingestion key cannot read reports.

Set `REPORT_FILE` to a new private file for a JSON snapshot. The report includes annual projections, missing models and budget overruns. It checks all pages of health and active exceptions, the most recent 25 visible jobs and the latest promoted scan per repository among 50 recent receipts. Those limits make it a digest. A failed or repeated page stops the report. Repeated runs can notify about the same outstanding issues.

To enable the Monday 04:32 UTC GitHub job, set repository variables `ECOSCAN_REPORTS=enabled` and `PUBLIC_ORIGIN`, then add the two report credentials as secrets. The job writes aggregate metrics to the GitHub Actions summary, which may be public. Enable it only where workflow readers can see those totals. For external alerts, add an HTTPS `SLACK_WEBHOOK` or `REPORT_WEBHOOK` secret. The former receives text and the latter aggregate JSON. A self-hosted scheduler with configured sendmail can use `ALERT_TO` for one mailbox. Local delivery requires `--notify` and a nonzero alert count. The GitHub job passes that flag. No recipient discovery or automatic email to individual developers occurs.

## Inventory from GitHub

Authenticate the GitHub CLI for the selected organization. Run `node operations/github.mjs ORG TENANT TEAM_ID` to preview accessible, active repositories, excluding forks. Results can include private repository names. Inspect the target PostgreSQL connection and team. Configure psql through a trusted service profile with certificate verification. Append `--apply` to import into that database. The operator needs temporary table, inventory, rollup and audit permissions. Each new row carries the GitHub default branch, remains unscanned, and queues a rollup. Existing repositories keep their owners and metadata. Reruns only add missing names. Organization membership changes, renames and removals need separate review.

## Flexible workload planning

Pass `node operations/windows.mjs forecast.json` a forecast from a source you have verified. The JSON object requires `region`, `source`, `issuedAt`, `deadline`, `energyKwh`, `durationMinutes`, and a `windows` array with `start`, `end`, `gridGPerKwh`. Include offsets on all timestamps. Use one region and a whole-job kWh estimate for a fixed workload. The tool ranks future slots long enough for the job before its deadline. It assumes constant intensity in each slot. Review forecast freshness and operational constraints yourself. The recommendation does not move workloads or prove savings.

## Database care

Set `ECOSCAN_PARTITIONS=enabled` with the [deployment variables](../DEPLOYMENT_INSTRUCTIONS.md) to extend partitions weekly on the direct Neon endpoint. The job also checks partition presence and prints a read-only retention preview. Run `psql -X -v ON_ERROR_STOP=1 -f operations/maintenance.sql` separately for a preview. Ages of 400 and 30 days are inspection thresholds. No raw scan or audit records are deleted.

For an authorized backup, use an encrypted destination and a restricted PostgreSQL service profile with the correct database and verified TLS. Retain backups according to tenant policy. They contain sensitive account, session and scan data. Test a trusted archive on a separate machine with sufficient temporary memory, Podman and the PostgreSQL 19 Alpine image already present.

```sh
umask 077
pg_dump -Fc --file="$ARCHIVE"
bash operations/verify-archive.sh "$ARCHIVE"
```

Use a new absolute path for `ARCHIVE`. The verification script restores into an ephemeral container with networking disabled, runs transactional partition checks and the retention preview, then stops the container. It skips owners and grants. Validate roles, credentials, point-in-time coverage and application reads separately before a recovery cutover.
