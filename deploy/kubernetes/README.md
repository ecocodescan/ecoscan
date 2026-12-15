# Managed deployment guide

This profile is for operators controlling the cluster, ingress, certificates and PostgreSQL endpoint. It has a different operational cost from a managed pilot.

![Proposed release sequence](../../docs/images/release.svg)

[Local runbook](../../LOCAL_SETUP.md) · [Deployment instructions](../../DEPLOYMENT_INSTRUCTIONS.md)

This is a Kustomize base for an existing Kubernetes cluster, an external PostgreSQL 19 service and a container registry. The example domains intentionally cannot resolve. There is no default cloud account, password, registry or public load balancer. Never run the local installers against a managed database.

## Prepare a release

1. Build the three release images with Podman from the workspace root. Scan the images and publish the approved digests to your registry through your normal release process. Keep the local sample profile out of the release.
2. Replace `registry.example.invalid` references with those digests in a deployment overlay and in the separate migration Job. Choose the replica count and connection budget. The autoscaler requests two to three API pods at 70% CPU utilization. Two web replicas are configured. Enable NetworkPolicy enforcement.
3. Supply the following resources through the deployment's secret manager. Use a dedicated namespace. Terminate incoming TLS at nginx by forwarding TCP 443 to the frontend Service on port 8443. Keep the API Service private. DNS, certificates and the database host must match.

```sh
podman build -f ecoscan-api/Dockerfile.e2e -t localhost/ecoscan-api:1 ecoscan-api
podman build -f dashboard/Dockerfile.e2e -t localhost/ecoscan-frontend:1 dashboard
podman build -f ecoscan-liquibase/Dockerfile -t localhost/ecoscan-liquibase:1 ecoscan-liquibase
kubectl kustomize deploy/kubernetes
```

| Kubernetes object | Contents |
|---|---|
| ConfigMap `ecoscan-ca` | `ecoscan-root-ca.crt` public CA bundle for both service certificates |
| ConfigMap `ecoscan-db-ca` | `ca.crt` for the database hostname |
| TLS Secret `ecoscan-api-tls` | Server certificate with SAN `ecoscan-api` and private key |
| TLS Secret `ecoscan-frontend-tls` | Certificate with public hostname and SAN `ecoscan-frontend`, and private key |
| Secret `ecoscan-api-config` | `DATABASE_URL` with limited DML credentials, independent random `JWT_SECRET`, `JWT_ISSUER`, `JWT_AUDIENCE`, `CORS_ALLOWED_ORIGINS` and `COOKIE_SECURE=true` |
| Secret `ecoscan-migrator` | `DB_HOST`, `DB_PORT`, `DB_NAME`, `DB_USER`, `DB_PASSWORD` for the schema owner |
| Secret `ecoscan-maintenance` | `PGHOST`, `PGPORT`, `PGDATABASE`, `PGUSER`, `PGPASSWORD` for partition maintenance |

## Rollout and recovery

Run `migrate.yaml` once per version and wait for the Job to complete successfully. Apply the rendered application base only after validating the migration. Grant the runtime role access to application tables and sequences. Review the [runtime grant list](../../ecoscan-liquibase/scripts/runtime-grants.sql) and adapt the role name. The readiness query checks representative privileges and fields through migration 010. Provision the first administrator using [a one-use invitation](../../ecoscan-api/ARCHITECTURE.md). Check readiness and a signed-in read, send one test receipt, verify the queue drains and then shift traffic. Test certificate renewal, restore, rollback and gateway configuration in staging.

The database must support verified TLS 1.3 and hybrid key exchange. Check this before selecting a provider. Restrict database ingress and workload egress through the environment's policies. Monitor the partition CronJob, backup age, auth failures, database headroom, error rates, rollup age and storage growth. This base was rendered locally. Cluster admission, real DNS, certificates, redundancy and managed database compatibility require staging validation.

## CLI publishers

Configure the target HTTPS URL, a trusted CA and a tenant-scoped ingestion credential in each CI environment. Use `--api-strict` for required delivery. If retries must survive loss of the runner, mount private encrypted storage and set `--queue-dir` per environment. Run `ecoscan publish retry` with the same directory, endpoint and fresh credentials to drain the local queue.

## Capacity and maintenance

Install the resource metrics API for the CPU autoscaler. With three API replicas and one surge pod, reserve up to 80 primary connections plus operator and migration headroom. A separate read endpoint has its own pool. The disruption budgets keep one API and one frontend pod available during voluntary disruptions. Validate node placement, capacity and gateway quotas in staging. The daily UTC job provisions six future months and runs bounded retention. Grant the maintenance identity the necessary table access. Review [the maintenance policy](../../ecoscan-liquibase/ARCHITECTURE.md) first.

### Frontend runtime

The frontend root filesystem is read-only. Three ephemeral mounts hold generated configuration, nginx scratch files and the copied leaf keypair. Preserve the service name in the API certificate, mount the public CA and review the [deployment guide](../../dashboard/DEPLOYMENT.md) before applying the base. Runtime environment variables contain no secrets.
