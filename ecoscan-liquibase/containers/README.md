# Migration test network

The PostgreSQL container is a local dependency. Hosted databases only need the one-shot migration job and its verified connection.

![The one-shot migration installs the PostgreSQL schema used for inventory, evidence, reviews, jobs and reporting.](../../docs/images/storage.svg)

[Local runbook](../../LOCAL_SETUP.md) · [Deployment instructions](../../DEPLOYMENT_INSTRUCTIONS.md)

`../install.sh up` runs this private Podman Compose project and resets its PostgreSQL 19 volume. Set `DB_PORT` to override the loopback publication. Within the network the database listens on 5432. Only the database gets its private leaf key. Liquibase receives a public trust root and separate database settings. Check the [database operations guide](../ARCHITECTURE.md) before using existing data.

## Reset scope

The test installer resets its disposable PostgreSQL volume. CLI history and pending payloads live on the host. Avoid replaying older metadata into a newly initialized scenario.

## Inspect the network without resetting it

Run from `ecoscan-liquibase/containers/` after starting this profile. The [Compose definition](compose.yaml) publishes only the database. The installer runs Liquibase with `run --rm`, so the absence of a stopped migration container is expected.

```sh
podman ps --filter name=ecoscan-liquibase-db
../install.sh logs
podman exec ecoscan-liquibase-db sh -ec \
  'psql -X -U "$POSTGRES_USER" -d "$POSTGRES_DB" -c "SELECT count(*) FROM databasechangelog"'
```

Expect ten applied changesets on a fresh update. If there is no ledger, confirm that the job ran `update` and connected to the intended database. A successful `validate` only checks the changelog. If JDBC fails before migration, verify the service hostname, CA mount and [entrypoint settings](../scripts/entrypoint.sh). The entrypoint requires `verify-full` and an existing root certificate file.

The local database socket used above checks the catalog only. Review the migration logs separately for the verified TCP connection. Preserve any diagnostic output you need before `../install.sh down` removes the volume.
