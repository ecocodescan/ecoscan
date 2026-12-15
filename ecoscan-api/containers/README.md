# Standalone API containers

Use this isolated network to reproduce local API behavior. Keep the reset command and local certificate authority out of persistent deployments.

![Local Podman integration](../../docs/images/local.svg)

[Local runbook](../../LOCAL_SETUP.md) · [Deployment instructions](../../DEPLOYMENT_INSTRUCTIONS.md)

Run `../install.sh up` from this directory. The Podman Compose project starts a private PostgreSQL instance, runs the Liquibase job, then starts the API after migration success. Database and API ports default to 5432 and 8444 on loopback. Both the installer and `../install.sh down` remove the local database volume. Use the [managed deployment](../../deploy/kubernetes/README.md) for persistent data.

`db/ssl-entrypoint.sh` installs the database leaf key under the PostgreSQL user, selects TLS 1.3 and X25519MLKEM768 and requires encrypted SCRAM connections. `db/init.sql` bootstraps extensions. The schema lives in the [Liquibase changelog](../../ecoscan-liquibase/db/changelog/db.changelog-master.yaml).

## Client checks

Use `ecoscan doctor --online` with the standalone API URL and trusted CA in the CLI environment. The probe calls `/health` without publishing a scan. Keep the standalone queue directory separate from integrated testing.

## API settings

This profile reads `JWT_PREVIOUS_SECRET`, `RATE_LIMIT_RPS` and `INGEST_QUEUE_CAPACITY` from Compose. The last setting limits concurrent in-process work. Persisted jobs are stored in PostgreSQL. Use [the API operations guide](../ARCHITECTURE.md) for authentication and queue semantics. Deploy Liquibase through 009 before updating an existing API.
