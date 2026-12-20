# Deployment profiles

Choose a deployment profile before configuring ingress. Keep the database outside the application container and preserve its data across releases.

![The managed pilot serves Pages publicly and separates the Render runtime connection from Actions migrations.](../../docs/images/cloud.svg)

| Decision | Managed pilot | Kubernetes base |
|---|---|---|
| API image | [Standalone Dockerfile](../Dockerfile) selected by Render | [Integrated Dockerfile](../Dockerfile.e2e) published to the operator's registry |
| Public entry | Pages Function forwards to a fixed Render origin | TCP forwarding to the nginx Service |
| TLS termination | Provider ingress, internal HTTP to Rust | Native HTTPS listener with mounted certificate and key |
| Migrations | [Actions database step](../../deploy/cloud/database.sh) | Separate [migration Job](../../deploy/kubernetes/migrate.yaml) |
| Maintenance | Optional weekly partition extension and retention preview | Daily extension and bounded cleanup |

[Local runbook](../../LOCAL_SETUP.md) · [Deployment instructions](../../DEPLOYMENT_INSTRUCTIONS.md)

Use the [Render Blueprint](render/render.yaml) for the managed pilot with Pages and Neon. Use the [workspace Kubernetes base](../../deploy/kubernetes/README.md) when controlling the application TLS listener. The Fly, Cloud Run and older GKE files here are historical references. Their transport, migration or secret settings conflict with the managed profile. Do not apply them directly.

For a different platform, run the same image with private PostgreSQL connectivity, an independent Liquibase job, verified hybrid TLS, a persistent database, externally managed credentials and a maintenance schedule. Preserve the API process between requests so its workers can complete. Give the process a shutdown grace period and keep at least one worker available. Validate server and database certificate names, the trust bundle and the allowed browser origins in staging.

## Capacity review

1. Budget all API primary pools including rolling surge and reserve connections for administration, migrations and monitoring. Budget an independent read pool if configured.
2. Monitor request latency by templated path, throttle responses, pending and failed scan jobs, rollup age and database lock waits. A route returning 202 measures enqueue latency. Track completion separately.
3. For a forecast of 100,000 scans per day, measure bytes per scan with representative finding counts. Establish a restore-tested archive and retention plan before deleting historical partitions.
4. Verify key overlap, revocation, issuer mapping, browser login and recovery after an interrupted job. Review the [local workload results](../../tests/RESULTS.md) before selecting service objectives.

## Validate a deployment in layers

1. **Process.** Check liveness and confirm the expected image or Git revision. A successful liveness response alone says nothing about database access.
2. **Storage.** Check readiness using the intended ingress path. Review the ordered migration ledger and runtime grants if readiness fails after an upgrade.
3. **Identity.** Use a test user to sign in, refresh and sign out. Verify the organization and role through the same hostname users will visit.
4. **Ingestion.** Submit an authorized test scan. Save the receipt and check promotion. For queued delivery also verify the terminal result and rollup age.
5. **Recovery.** Record the prior working version and a tested database recovery point. If a later check fails, keep the last compatible frontend while investigating. Application rollback does not reverse migrations.
