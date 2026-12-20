# Standalone API containers

Use this isolated network to reproduce local API behavior. Keep the reset command and local certificate authority out of persistent deployments.

![The Rust API commits scans and processes jobs independently of the dashboard.](../../docs/images/delivery.svg)

[Local runbook](../../LOCAL_SETUP.md) · [Deployment instructions](../../DEPLOYMENT_INSTRUCTIONS.md)

Run `../install.sh up` from this directory. The Podman Compose project starts a private PostgreSQL instance, runs the Liquibase job, then starts the API after migration success. Database and API ports default to 5432 and 8444 on loopback. Both the installer and `../install.sh down` remove the local database volume. Use the [managed deployment](../../deploy/kubernetes/README.md) for persistent data.

`db/ssl-entrypoint.sh` installs the database leaf key under the PostgreSQL user, selects TLS 1.3 and X25519MLKEM768 and requires encrypted SCRAM connections. `db/init.sql` bootstraps extensions. The schema lives in the [Liquibase changelog](../../ecoscan-liquibase/db/changelog/db.changelog-master.yaml).

## Client checks

Use `ecoscan doctor --online` with the standalone API URL and trusted CA in the CLI environment. The probe calls `/health` without publishing a scan. Keep the standalone queue directory separate from integrated testing.

## API settings

This profile reads `JWT_PREVIOUS_SECRET`, `RATE_LIMIT_RPS` and `INGEST_QUEUE_CAPACITY` from Compose. The last setting limits concurrent in-process work. Persisted jobs are stored in PostgreSQL. Use [the API operations guide](../ARCHITECTURE.md) for authentication and queue semantics. Deploy Liquibase through 010 before updating an existing API.

## Diagnose startup in dependency order

The [standalone Compose file](compose.yaml) uses its own database. The command below reads container state and recent logs after `../install.sh up`. Run from `ecoscan-api/containers/`. Both starting and stopping this profile wipe its database.

```sh
podman ps -a --filter name=ecoscan-api
podman logs --tail 40 ecoscan-api-db
podman logs --tail 40 ecoscan-api-liquibase
podman logs --tail 40 ecoscan-api
```

1. Look for a healthy database. The published host port can change while the service inside the network still uses `ecoscan-db:5432`.
2. Check the migration exit status. A successful one-shot container stays exited. For a failure, inspect its first error and confirm the image contains the matching changelog.
3. Wait for the Rust health check. If `/healthz` works and `/readyz` fails, investigate verified database connectivity, schema and grants before changing a browser setting.
4. Read the [served schema](https://localhost:8444/api/v1/openapi.yaml). This profile has no dashboard container. Use the [integrated installer](../../LOCAL_SETUP.md) for browser persistence checks after stopping the standalone stack.

Keep local logs private. The installer reuses the name `ecoscan-api`, so a running integrated stack can conflict even when a port is changed.
