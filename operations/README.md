# EcoScan operations

Run the Node scripts with Node 26 from the repository root. Only the pull request summary runs automatically on a pull request. Configure each optional job separately in [the operations workflow](../.github/workflows/operations.yml).

## Choose the least disruptive check

| Task | First step | What can change |
|---|---|---|
| Summarize the fleet | `node operations/report.mjs` | Reads via a user session. A report file is optional. Notifications require `--notify` and an alert. |
| Discover repositories | `node operations/github.mjs ORG TENANT TEAM_ID` | The preview lists names. `--apply` writes inventory, rollup work and audit events. |
| Compare job times | `node operations/windows.mjs forecast.json` | Reads the supplied file and prints a recommendation. |
| Check retention | `psql -X -v ON_ERROR_STOP=1 -f operations/maintenance.sql` | Read-only counts and partition checks. The hosted partition operation extends ranges first. |
| Rehearse recovery | `bash operations/verify-archive.sh "$ARCHIVE"` | Restores a trusted dump into a new ephemeral container. |

## Weekly sustainability report

Run `node operations/report.mjs` with an HTTPS `ECOSCAN_API_URL` and a short-lived user `ECOSCAN_API_TOKEN`. A scheduled job can instead use `REPORT_EMAIL` and `REPORT_PASSWORD` for a dedicated account. Prefer a viewer. Jobs are visible according to that account's permissions. Only administrators can see other users' jobs. An ingestion key cannot read reports.

Set `REPORT_FILE` to a new private file for a JSON snapshot. The report includes annual projections, missing models and budget overruns. It checks all pages of health and active exceptions, the most recent 25 visible jobs and the latest promoted scan per repository among 50 recent receipts. Those limits make it a digest. A failed or repeated page stops the report. Repeated runs can notify about the same outstanding issues.

To enable the Monday 04:32 UTC GitHub job, set repository variables `ECOSCAN_REPORTS=enabled` and `PUBLIC_ORIGIN`, then add the two report credentials as secrets. The job writes aggregate metrics to the GitHub Actions summary, which may be public. Enable it only where workflow readers can see those totals. For external alerts, add an HTTPS `SLACK_WEBHOOK` or `REPORT_WEBHOOK` secret. The former receives text and the latter aggregate JSON. A self-hosted scheduler with configured sendmail can use `ALERT_TO` for one mailbox. Local delivery requires `--notify` and a nonzero alert count. The GitHub job passes that flag. No recipient discovery or automatic email to individual developers occurs.

### Interpret an alert

Start with the report time, visible repository count and number without models. A stale repository has an old observation. An unscanned repository needs its first eligible publication. Check **Scans → health** and the default branch before re-running CI. For failed jobs, open **Scans → jobs** using an account with access to that submission. Use **Governance** to review exceptions expiring in the next seven days.

The [report implementation](report.mjs) compares negative remaining budget amounts with zero. A negative remainder of 50 kWh appears as a 50 kWh overrun. Zero reported regressions only covers the newest promoted receipt per repository found among the 50 recent receipts. Report snapshots use exclusive creation. Choose a fresh path if the previous report already exists.

## Inventory from GitHub

Authenticate the GitHub CLI for the selected organization. Run `node operations/github.mjs ORG TENANT TEAM_ID` to preview accessible, active repositories, excluding forks. Results can include private repository names. Inspect the target PostgreSQL connection and team. Configure psql through a trusted service profile with certificate verification. Append `--apply` to import into that database. The operator needs temporary table, inventory, rollup and audit permissions. Each new row carries the GitHub default branch, remains unscanned, and queues a rollup. Existing repositories keep their owners and metadata. Reruns only add missing names. Organization membership changes, renames and removals need separate review.

For example, `node operations/github.mjs example-org acme 42` previews repositories visible in the GitHub organization `example-org`. The destination is team 42 in the EcoScan tenant `acme`. Preview does not verify that database mapping. The [import transaction](inventory.sql) checks the team against the tenant before inserting. Check **Scans → unscanned** after the import and confirm that existing owners are unchanged.

## Flexible workload planning

Pass `node operations/windows.mjs forecast.json` a forecast from a source you have verified. The JSON object requires `region`, `source`, `issuedAt`, `deadline`, `energyKwh`, `durationMinutes`, and a `windows` array with `start`, `end`, `gridGPerKwh`. Include offsets on all timestamps. Use one region and a whole-job kWh estimate for a fixed workload. The tool ranks future slots long enough for the job before its deadline. It assumes constant intensity in each slot. Review forecast freshness and operational constraints yourself. The recommendation does not move workloads or prove savings.

![For a one-hour job the 30-minute slot is too short. At two kWh the later feasible slot uses 240 grams versus 600 grams.](../docs/images/windows.svg)

Save this illustrative input as `forecast.json`. Replace the dates with a current forecast before using the CLI. The issue time must be in the past and candidates must begin in the future.

```json
{
  "region": "example-west",
  "source": "training forecast",
  "issuedAt": "2026-12-15T08:00:00Z",
  "deadline": "2026-12-15T14:00:00Z",
  "energyKwh": 2,
  "durationMinutes": 60,
  "windows": [
    {"start":"2026-12-15T10:00:00Z","end":"2026-12-15T11:00:00Z","gridGPerKwh":300},
    {"start":"2026-12-15T11:00:00Z","end":"2026-12-15T11:30:00Z","gridGPerKwh":80},
    {"start":"2026-12-15T12:00:00Z","end":"2026-12-15T13:00:00Z","gridGPerKwh":120}
  ]
}
```

At 09:00 UTC in this example, the [ranking function](windows.mjs) discards the 30-minute window and recommends noon. The estimate falls from 600 to 240 g CO₂e for the same job. Equal estimates sort by earliest start. If no slot fits, check duration, deadline and offsets before seeking another forecast.

## Database care

Set `ECOSCAN_PARTITIONS=enabled` with the [deployment variables](../DEPLOYMENT_INSTRUCTIONS.md) to extend partitions weekly on the direct Neon endpoint. The job also checks partition presence and prints a read-only retention preview. Run `psql -X -v ON_ERROR_STOP=1 -f operations/maintenance.sql` separately for a preview. Ages of 400 and 30 days are inspection thresholds. No raw scan or audit records are deleted.

For an authorized backup, use an encrypted destination and a restricted PostgreSQL service profile with the correct database and verified TLS. Retain backups according to tenant policy. They contain sensitive account, session and scan data. Test a trusted archive on a separate machine with sufficient temporary memory, Podman and the PostgreSQL 19 Alpine image already present.

```sh
umask 077
pg_dump -Fc --file="$ARCHIVE"
bash operations/verify-archive.sh "$ARCHIVE"
```

Use a new absolute path for `ARCHIVE`. The verification script restores into an ephemeral container with networking disabled, runs transactional partition checks and the retention preview, then stops the container. It skips owners and grants. Validate roles, credentials, point-in-time coverage and application reads separately before a recovery cutover.

### What a restore drill proves

The [verifier](verify-archive.sh) requires a nonempty absolute archive path. It streams into a network-isolated PostgreSQL instance with temporary storage, stops on the first restore error, then executes [transactional verification](../ecoscan-liquibase/scripts/verify.sql) and the [maintenance preview](maintenance.sql). A successful restore can still fail the preview if the original archive lacks upcoming partitions.

Record archive date, PostgreSQL version, elapsed restore time, ledger version and any failing step. The drill skips owners and grants. Confirm those independently under the intended runtime role and rehearse a signed-in read before declaring a recovery environment usable.
