# PostgreSQL operations

Prefer additive migrations followed by application rollout, backfill and a later cleanup release. Keep the previous API compatible until the rollback window closes.

![The database separates inventory, per-scan evidence, review history, queued work and reporting data.](../docs/images/storage.svg)

[Local runbook](../LOCAL_SETUP.md) · [Deployment instructions](../DEPLOYMENT_INSTRUCTIONS.md)

The migration and application identities are separate in a managed deployment. Grant the migrator ownership of the application schema, partition function and migration ledger. Grant the API role only the necessary table and sequence operations in its schema. Keep changeset metadata and DDL permissions away from the runtime account. Provision extensions through an operator if your provider restricts them. Give the scheduler the privileges required to create partitions.

Use `DB_HOST`, `DB_PORT`, `DB_NAME`, `DB_USER`, `DB_PASSWORD`, `DB_SSL_MODE=verify-full` and `DB_SSL_ROOT_CERT`. Connect directly to the database for DDL. The default Java profile requires TLS 1.3 using X25519MLKEM768. The Neon job overrides the named group restriction for managed TLS while retaining TLS 1.3 and hostname verification. Confirm the hostname is in the certificate. The entrypoint rejects a raw `LIQUIBASE_URL` that could override verification.

## Trace data by lifetime

| Question | Relations to inspect | Why they differ |
|---|---|---|
| Who owns this service? | `organizations`, `teams`, `repositories` | An inventory row can exist before the first eligible scan. |
| What was received? | `scans` and `scan_findings` | Use the organization and scan UUID for evidence. Multiple occurrences may share one fingerprint. |
| What is current? | `repositories.latest_scan_id`, `latest_observed_at` and `finding_state` | The most recently received scan may be an older observation or a component. |
| Who changed an assignment? | `finding_events` and `audit_events` | A review changes current work while earlier scan evidence stays intact. |
| Why are totals stale? | `scan_jobs`, `rollup_jobs` and `org_overview_rollups` | One queue accepts work before scan persistence. The other tracks aggregate refresh after persistence. |
| What can be compared over time? | `daily_metrics` and `measurements` | Daily snapshots and operator-supplied windows have different units and provenance. |

See the [promotion example](../ARCHITECTURE.md#which-scan-changes-the-score) before inferring current status from receipt order.

## Migration safety

1. Back up the database and rehearse restoration on a separate instance. Measure table rewrite and index build time with realistic data. Version 006 widens counters and may require a maintenance window.
2. Run the same image with `ECOSCAN_LIQUIBASE_COMMAND=validate` and preview the update SQL on a staging clone. Apply `update` once with the provider's schema-owner credentials.
3. Confirm the ten entries through `010-account-recovery-and-scope` in `databasechangelog`, check the following queries and then deploy the API. A repeated successful run must apply zero new changesets.
4. Version 005 clears generated repository series and removes sample values from unscanned rows. Rolling back DDL cannot recover those old values. Restore the backup if a data reversal is required.

```sql
SELECT id, author, dateexecuted FROM databasechangelog ORDER BY orderexecuted;
SELECT count(*) AS jobs, max(now() - queued_at) AS oldest FROM rollup_jobs;
SELECT version, count(*) FROM pg_stat_ssl WHERE ssl GROUP BY version;
SELECT 'scans' AS relation, count(*) FROM scans_default
UNION ALL SELECT 'findings', count(*) FROM scan_findings_default
UNION ALL SELECT 'telemetry', count(*) FROM telemetry_samples_default
UNION ALL SELECT 'audit', count(*) FROM audit_events_default;
```

Use UTC for provisioning and all maintenance. Version 007 pins the partition function to UTC even when the scheduler uses another time zone. This affects future maintenance calls only. Inspect existing boundaries with `pg_get_expr(relpartbound, oid)` before upgrading an installation previously provisioned in a different time zone. Repair non-UTC ranges before extending the schedule. After confirming no rows in the default partitions overlap new ranges, run `SELECT ensure_monthly_partitions(6)` monthly. Repair misplaced rows before attaching overlapping partitions. A [CronJob](../deploy/kubernetes/partitions.yaml) is provided. Align backups and archival with retention and the retry window. The Kubernetes CronJob runs daily at 02:20 UTC. The optional hosted workflow extends partitions weekly and previews retention without pruning. Raw partitions, audit records and idempotency hashes are retained until the operator archives them.

## Delivery boundary

Only accepted scan envelopes enter PostgreSQL. CLI SQLite v7 history and queued payloads sit outside the Liquibase changelog. Resetting the local PostgreSQL volume leaves the host queue intact. Use a dedicated queue directory for disposable environments.

## Upgrade and retention

Apply 008 through 010 before upgrading the API. Plan index builds and a maintenance window for the latest-observation and current-finding backfill on large partitions. The backfill only seeds current findings and does not invent historical lifecycle events. Production requires PostgreSQL 19 for this profile. Include the new tables and sequences in explicit grants. Keep writes to federated_subjects restricted to the identity administrator.

Run `SELECT prune_operational_data(10000)` as the maintenance role. Each transaction removes at most that many terminal job rows older than 30 days and that many UTC summaries older than 400 days. Repeat if the removal rate falls behind. Queued payloads remain until processing. The local verification script exercises this function in a transaction and rolls back. Confirm retention requirements and backup recovery before enabling the schedule.

## Neon permissions

The initial admin owns the database and installs pgcrypto. The migrator owns the application tables, maintenance functions and Liquibase ledger. The [current grants](scripts/runtime-grants.sql) allow the runtime role to select, insert and delete invitations and password recovery records. The API restricts account administration to authorized sessions. Parent partition grants cover ordinary writes through parent relations. Direct partition maintenance stays with the owner. Review [explicit grants](scripts/runtime-grants.sql) whenever a new relation, sequence, upsert or worker path is introduced. Run [the hosted job](../deploy/cloud/database.sh) against a dedicated direct endpoint and keep local overrides out of the job.

## Migration 010

The scan index starts with tenant, repository, branch, scope and rule digest and orders observations by time and ID. Scope and manifest details stay in provenance JSONB. Recovery has one pending digest per user with a unique token hash and expiry. Reissue, revocation and redemption delete old grants transactionally. The runtime role can insert, read and delete both kinds of codes. The [archive verifier](../operations/verify-archive.sh) restores a trusted custom dump into an isolated ephemeral database and runs partition verification there.

## Interpret the verification queries

- **Ledger.** Compare each returned ID to the [master](db/changelog/db.changelog-master.yaml). A row count alone cannot identify a missing or substituted change. If a migration appears locked, establish whether its owner is still running before intervening.
- **Queue.** Zero rows and a null oldest age mean the rollup queue is empty. A rising oldest age across samples warrants checking application workers and lock waits. It says nothing about a pending CLI outbox.
- **TLS.** The grouped session query counts encrypted sessions visible to this connection. An internal local socket can have a different transport. Check the application connection and host verification independently.
- **Default partitions.** Any nonzero count calls for checking row timestamps against the next range. Do that before extending the horizon. Never discard rows just to make a new partition attach.

The [read-only maintenance report](../operations/maintenance.sql) checks membership of the current month plus six future months. The [transactional verifier](scripts/verify.sql) deliberately starts in Asia/Kolkata, extends through month seven twice, checks all 32 UTC bounds and rolls back. It takes DDL locks, so use a disposable clone for this stronger test.
