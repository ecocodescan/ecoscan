# Database migrations

Keep the changelog and both application consumers in the same revision. Preserve applied changesets and use a dedicated migration identity on persistent databases.

![Proposed release sequence](../docs/images/release.svg)

[Local runbook](../LOCAL_SETUP.md) · [Deployment instructions](../DEPLOYMENT_INSTRUCTIONS.md)

Liquibase 5.0.5 runs as a one-shot Podman job using Java 25 and the checked PostgreSQL JDBC driver. The application never applies SQLx schema files at startup.

Run `./install.sh up` to create a disposable PostgreSQL 19 instance, wait for readiness, and apply the changelog. **This resets the local database.** Inspect `./install.sh logs` and stop with `./install.sh down`. The main installer uses the same migration sources.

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

Use the [Actions database step](../deploy/cloud/database.sh) and [reviewed grants](scripts/runtime-grants.sql) for Neon. Run migrate once before importing the Render service. Run partitions monthly to extend the UTC partition horizon. Assign a named operator to this task. The workflow never drops the database or prunes stored scans.

## Upgrade and verification

Apply 010 before updating API replicas. Allow time for the partitioned history index. Rerun [runtime grants](scripts/runtime-grants.sql) as the owner. Check readiness and use the [maintenance guide](../operations/README.md) for weekly partition checks, retention previews and restore drills. No existing scans or audit records are removed by 010.
