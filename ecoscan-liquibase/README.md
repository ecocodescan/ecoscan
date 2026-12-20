# Database migrations

Keep the changelog and both application consumers in the same revision. Preserve applied changesets and use a dedicated migration identity on persistent databases.

![Inventory, evidence, review, background work and reporting tables in PostgreSQL.](../docs/images/storage.svg)

[Local runbook](../LOCAL_SETUP.md) · [Deployment instructions](../DEPLOYMENT_INSTRUCTIONS.md)

Liquibase 5.0.5 runs as a one-shot Podman job using Java 25 and the checked PostgreSQL JDBC driver. The application never applies SQLx schema files at startup.

Run `./install.sh up` to create a disposable PostgreSQL 19 instance, wait for readiness, and apply the changelog. **This resets the local database.** Inspect `./install.sh logs` and stop with `./install.sh down`. The main installer uses the same migration sources.

## Inspect a fresh migration

Run the following from `ecoscan-liquibase/` only with a disposable database. The installer rebuilds the migration image, starts PostgreSQL, waits for it and runs a temporary job. It leaves PostgreSQL running for inspection.

```sh
./install.sh up
./install.sh logs
podman exec ecoscan-liquibase-db sh -ec \
  'psql -X -U "$POSTGRES_USER" -d "$POSTGRES_DB" -c "SELECT id, exectype FROM databasechangelog ORDER BY orderexecuted"'
```

Expect ten entries, ending with `010-account-recovery-and-scope`. An empty application database still has this migration history. Stop with `./install.sh down` when finished. **Shutdown also removes the standalone volume.** Running `up` again tests a fresh installation. To test an upgrade, apply the job to a preserved staging clone using the [migration safety procedure](ARCHITECTURE.md#migration-safety).

## Read the changelog

| Change | Purpose |
|---|---|
| 001 | Extensions, organizations and overview rollups |
| 002 | Users, sessions and service API keys |
| 003 | Teams, membership and repository state |
| 004 | Monthly scans, findings, telemetry and audit partitions, plus the idempotency ledger |
| 005 | Invitations, typed request digests, carbon model provenance, pending repositories, rollup jobs and observed daily values |
| 006 | 64-bit team totals, age indexes for pending jobs and request hashes |
| 007 | UTC month boundaries for scheduled partition creation regardless of the caller's time zone |
| 008 | Observation times, provenance, branch indexes, jobs, review events, settings, measurements and invitation roles |
| 009 | Pre-linked external subjects, repository freshness, current-finding backfill and bounded maintenance |
| 010 | One-use password recovery and scoped scan history index |

The [partition verification script](scripts/verify.sql) runs from `tests/live.sh` on the local disposable stack. It creates future partitions twice inside a transaction, checks four tables over eight months and rolls back. Run it only where acquiring temporary DDL locks is acceptable.

The master file is [db.changelog-master.yaml](db/changelog/db.changelog-master.yaml). Add a numbered file and include it in order. Never edit a deployed changeset. Use [operations and recovery](ARCHITECTURE.md) for an existing database.

## CLI storage

The CLI uses its own SQLite migration for component scores and benchmark commits. Its optional delivery queue also lives on the client. No PostgreSQL changeset is needed for those files. The [CLI guide](../ecoscan-cli/README.md) covers client recovery.

## Hosted database

Use the [Actions database step](../deploy/cloud/database.sh) and [reviewed grants](scripts/runtime-grants.sql) for Neon. Run migrate once before importing the Render service. Run `partitions` monthly for manual maintenance or enable the weekly [operations workflow](../.github/workflows/operations.yml). Assign a named operator to this task. The workflow never drops the database or prunes stored scans.

## Upgrade and verification

Apply 010 before updating API replicas. Allow time for the partitioned history index. Rerun [runtime grants](scripts/runtime-grants.sql) as the owner. Check readiness and use the [maintenance guide](../operations/README.md) for weekly partition checks, retention previews and restore drills. No existing scans or audit records are removed by 010.

## Review a proposed changeset

1. Add a new numbered SQL file under [changes](db/changelog/changes) with a unique changeset ID. Append its include to the master. Preserve every applied changeset.
2. Identify data rewrites, partitioned indexes, new sequences and any SQL the previous API must still run. Plan how to recover data if a reversal would lose it.
3. Review [runtime grants](scripts/runtime-grants.sql), readiness and [verification SQL](scripts/verify.sql) together. A schema owner can successfully exercise operations that fail for the runtime identity.
4. Rehearse both an empty install and an upgrade on representative data. Check the ledger and a second update against the same database. The second update should apply zero changes.
5. Verify session creation, scan ingestion and an authenticated read through the API before releasing the dashboard.
