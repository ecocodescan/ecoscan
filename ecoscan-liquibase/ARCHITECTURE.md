# PostgreSQL operations

Prefer additive migrations followed by application rollout, backfill and a later cleanup release. Keep the previous API compatible until the rollback window closes.

![Proposed release sequence](../docs/images/release.svg)

[Local runbook](../LOCAL_SETUP.md) · [Deployment instructions](../DEPLOYMENT_INSTRUCTIONS.md)

The migration and application identities are separate in a managed deployment. Grant the migrator ownership of the application schema, partition function and migration ledger. Grant the API role only the necessary table and sequence operations in its schema. Keep changeset metadata and DDL permissions away from the runtime account. Provision extensions through an operator if your provider restricts them. Give the scheduler the privileges required to create partitions.

Use `DB_HOST`, `DB_PORT`, `DB_NAME`, `DB_USER`, `DB_PASSWORD`, `DB_SSL_MODE=verify-full` and `DB_SSL_ROOT_CERT`. Connect directly to the database for DDL. The default Java profile requires TLS 1.3 using X25519MLKEM768. The Neon job overrides the named group restriction for managed TLS while retaining TLS 1.3 and hostname verification. Confirm the hostname is in the certificate. The entrypoint rejects a raw `LIQUIBASE_URL` that could override verification.

## Migration safety

1. Back up the database and rehearse restoration on a separate instance. Measure table rewrite and index build time with realistic data. Version 006 widens counters and may require a maintenance window.
2. Run the same image with `ECOSCAN_LIQUIBASE_COMMAND=validate` and preview the update SQL on a staging clone. Apply `update` once with the provider's schema-owner credentials.
3. Confirm the nine entries in `databasechangelog`, check the following queries and then deploy the API. A repeated successful run must apply zero new changesets.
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

Use UTC for provisioning and all maintenance. Version 007 pins the partition function to UTC even when the scheduler uses another time zone. This affects future maintenance calls only. Inspect existing boundaries with `pg_get_expr(relpartbound, oid)` before upgrading an installation previously provisioned in a different time zone. Repair non-UTC ranges before extending the schedule. After confirming no rows in the default partitions overlap new ranges, run `SELECT ensure_monthly_partitions(6)` monthly. Repair misplaced rows before attaching overlapping partitions. A [CronJob](../deploy/kubernetes/partitions.yaml) is provided. Align backups and archival with retention and the retry window. The deployment runs maintenance daily. Raw partitions, audit records and idempotency hashes are retained until the operator archives them.

## Delivery boundary

Only accepted scan envelopes enter PostgreSQL. CLI SQLite v7 history and queued payloads sit outside the Liquibase changelog. Resetting the local PostgreSQL volume leaves the host queue intact. Use a dedicated queue directory for disposable environments.

## Upgrade and retention

Apply 008 through 010 before upgrading the API. Plan index builds and a maintenance window for the latest-observation and current-finding backfill on large partitions. The backfill only seeds current findings and does not invent historical lifecycle events. Production requires PostgreSQL 19 for this profile. Include the new tables and sequences in explicit grants. Keep writes to federated_subjects restricted to the identity administrator.

Run `SELECT prune_operational_data(10000)` as the maintenance role. Each transaction removes at most that many terminal job rows older than 30 days and that many UTC summaries older than 400 days. Repeat if the removal rate falls behind. Queued payloads remain until processing. The local verification script exercises this function in a transaction and rolls back. Confirm retention requirements and backup recovery before enabling the schedule.

## Neon permissions

The initial admin owns the database and installs pgcrypto. The migrator owns the application tables, maintenance functions and Liquibase ledger. The runtime role may consume an invitation but cannot create one. Parent partition grants cover ordinary writes through parent relations. Direct partition maintenance stays with the owner. Review [explicit grants](scripts/runtime-grants.sql) whenever a new relation, sequence, upsert or worker path is introduced. Run [the hosted job](../deploy/cloud/database.sh) against a dedicated direct endpoint and keep local overrides out of the job.

## Migration 010

The scan index starts with tenant, repository, branch, scope and rule digest and orders observations by time and ID. Scope and manifest details stay in provenance JSONB. Recovery has one pending digest per user with a unique token hash and expiry. Reissue, revocation and redemption delete old grants transactionally. The runtime role can insert, read and delete both kinds of codes. The [archive verifier](../operations/verify-archive.sh) restores a trusted custom dump into an isolated ephemeral database and runs partition verification there.
