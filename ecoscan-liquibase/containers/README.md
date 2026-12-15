# Migration test network

The PostgreSQL container is a local dependency. Hosted databases only need the one-shot migration job and its verified connection.

![Local Podman integration](../../docs/images/local.svg)

[Local runbook](../../LOCAL_SETUP.md) · [Deployment instructions](../../DEPLOYMENT_INSTRUCTIONS.md)

`../install.sh up` runs this private Podman Compose project and resets its PostgreSQL 19 volume. Set `DB_PORT` to override the loopback publication. Within the network the database listens on 5432. Only the database gets its private leaf key. Liquibase receives a public trust root and separate database settings. Check the [database operations guide](../ARCHITECTURE.md) before using existing data.

## Reset scope

The test installer resets its disposable PostgreSQL volume. CLI history and pending payloads live on the host. Avoid replaying older metadata into a newly initialized scenario.
