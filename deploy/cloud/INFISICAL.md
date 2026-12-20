# EcoScan credentials and secret synchronization

[Deployment security review](SECURITY.md) · [Release and recovery](../../DEPLOYMENT_INSTRUCTIONS.md) · [Infisical](https://app.infisical.com/)

GitHub Actions obtains deployment credentials at job time. Infisical also pushes runtime settings directly to Render and Cloudflare. A successful sync changes provider configuration. Verify the running deployment separately after rollout.

## Sources and consumers

| Project | Environment and path | Intended values | Consumer |
|---|---|---|---|
| `ecoscan-deployment` | prod `/` | `ECOSCAN_ORIGIN_TOKEN`, `RENDER_API_KEY`, `CLOUDFLARE_API_TOKEN` | Deploy pilot |
| `ecoscan-migrations` | prod `/` | `NEON_MIGRATION_PASSWORD` | Migration job and optional maintenance |
| `ecoscan-api` | prod `/` | Runtime `DATABASE_URL`, `JWT_SECRET`, `ECOSCAN_ORIGIN_TOKEN` | Source of three references below |
| `ecoscan-api` | prod `/render` | Three references with the same names as their sources | Render service environment |
| `ecoscan-edge` | prod `/` | `NEON_DATABASE`, `NEON_REALTIME_SECRET`, `ECOSCAN_ORIGIN_TOKEN` | Encrypted Pages production bindings |
| `ecoscan-database` | prod `/` | Database owner connection strings | Database administrators only |
| `ecoscan-development` | dev `/` | Local Compose settings | Local developers |

**Access review, 20 December 2026.** Both provider deployment key names remain in the development project in dev, staging and prod. Original entries were retained during migration. Review who can read them before granting development access. Avoid exporting that entire project into local shells. The API project root also contains an extra entry named `ecoscan-render`. It is excluded from the Render sync. Review its purpose separately from the organization App Connection with the same name. Never copy provider management keys into runtime environments.

## Exact sync settings

| Setting | Render | Cloudflare Pages |
|---|---|---|
| Sync | `ecoscan-render-production` | `ecoscan-pages-production` |
| App Connection | `ecoscan-render`, organization scope | `ecoscan-pages`, edge project |
| Source | `ecoscan-api` → Production → `/render` | `ecoscan-edge` → Production → `/` |
| Destination | `ecoscan-api-pilot` → service → environment variables | `ecoscan-dashboard` → production → `secret_text` |
| Subfolders | Excluded | Excluded |
| Automatic sync | Enabled | Enabled |
| Destination deletion | Prevented | Prevented |
| Rollout | Automatic redeployment disabled | Publish a production deployment and verify the running bindings |

[Infisical syncs the selected folder](https://infisical.com/docs/integrations/secret-syncs/overview), including imports. Keep the Render folder free of imports. Point each reference at its root source in the same project.

| Name in `/render` | Literal reference expression |
|---|---|
| `DATABASE_URL` | `${prod.DATABASE_URL}` |
| `JWT_SECRET` | `${prod.JWT_SECRET}` |
| `ECOSCAN_ORIGIN_TOKEN` | `${prod.ECOSCAN_ORIGIN_TOKEN}` |

Edit values at the root and leave the references intact. Never point the Render sync at the project root. Keep preview bindings empty. With deletion prevention enabled, removing an entry in Infisical can leave its old value at the destination. Remove a retired destination entry explicitly after confirming it is unused.

### Recreate a connection

1. [Render](https://render.com/docs/api-keys) needs two purposes separated. Give the deployment key Services Read and Deploys Run. Give a **different key** Services Read and Environment variables and secret files Read & Write for the target workspace. Store the second key only in the [Render App Connection](https://infisical.com/docs/integrations/app-connections/render). Prefer a connection scoped to the API project for new setups.
2. For [Cloudflare](https://infisical.com/docs/integrations/app-connections/cloudflare), restrict Account Settings Read and Cloudflare Pages Edit to the intended account. The pilot used the deployment token to initialize the edge connection. Rotating the vault copy alone does not update the stored connection. Consider separate keys for CI and sync.
3. In the intended Infisical project, open **Integrations → App Connections**. Confirm the provider account, scope and access. Then open **Secret Syncs**. Check for an existing sync before adding one. Use the exact source and destination above.
4. Compare the resolved source with the existing destination in memory. Stop on unexpected entries or mismatches. The initial operation overwrites matching destination keys, with unrelated key deletion disabled. Verify success, the destination key set and the live revision. Keep service redeploys under release control.

## GitHub trust and permissions

[GitHub OIDC](https://docs.github.com/en/actions/concepts/security/openid-connect) exchanges a signed job identity for a five-minute Infisical session. The provider API tokens it retrieves retain their own lifetimes. The repository had zero Actions secrets at review. Its optional reporting workflow remains disabled and would need separate credentials.

The issuer is `https://token.actions.githubusercontent.com` and the audience is `https://app.infisical.com`. All three viewer identities restrict repository name, numeric repository ID, numeric owner ID, main ref and exact workflow reference. The two deploy identities also require `workflow_dispatch`. Recheck bindings after renames or transfers.

| Workflow | Identity variable | Project ID variable | Use |
|---|---|---|---|
| [deploy.yml](../../.github/workflows/deploy.yml) | `INFISICAL_DEPLOY_IDENTITY` | `INFISICAL_DEPLOY_PROJECT` | Readiness, provider access and publication |
| deploy.yml | `INFISICAL_MIGRATION_IDENTITY` | `INFISICAL_MIGRATION_PROJECT` | Ledger checks and schema changes |
| [operations.yml](../../.github/workflows/operations.yml) | `INFISICAL_MAINTENANCE_IDENTITY` | `INFISICAL_MIGRATION_PROJECT` | Partition maintenance if enabled |

Viewer access can cover other environments in the assigned project. The deploy identities both trust the same workflow. Selecting a single secret in one step limits what that step loads, but does not independently limit what a modified trusted workflow could request. Review changes to jobs with `id-token: write` and their scripts as privileged changes.

## Verification record

On 20 December 2026 both automatic syncs reported success. The Render test created a temporary nonsecret root value and a matching reference under `/render`. The new setting appeared in roughly seven seconds. Changing only the root value propagated in roughly another seven seconds. Cleanup removed the marker in Infisical and explicitly at Render. All 22 original settings matched afterwards and the deployment ID stayed the same.

For Pages, production binding types and preview isolation were verified. Successful protected API routing exercised the shared origin token. Encrypted values are masked by the provider. The presence of the Realtime bindings does not prove the unpublished live query works in this release.

## Rotation and recovery

- **Deployment credentials.** Issue a replacement with the smallest necessary scope, update its vault entry and any App Connection that uses it, and run `verify`. A successful read can coexist with a forbidden upload. Confirm the intended write in a controlled release before revoking the old key. Revoke compromised keys immediately.
- **Shared origin token.** Coordinate the deployment, API and edge project roots. The current service accepts one value. A mismatch can break routing and the workflow's own readiness check. Use a maintenance window with provider access available, or first implement and test dual-token acceptance. Verify both syncs, roll out the API and Pages, then test private readiness, public routing and direct-origin rejection. Restore a consistent known-good set if safe.
- **JWT signing.** Plan an overlap using the API's optional `JWT_PREVIOUS_SECRET`. The current three references do not include it. Add a temporary reference for the overlap, verify rollout, then retire the old key and remove the temporary setting at both ends. Revoke affected sessions after suspected exposure.
- **Neon.** Coordinate runtime role changes with `ecoscan-api` and a controlled connection restart. Change migration credentials separately in `ecoscan-migrations`. Check the ledger with `verify`. Keep database owner access out of Actions.
- **Sync failed.** Check last successful sync time, connection permissions, account, environment, folder and destination. Reconcile configuration before retrying. Do not enable deletion to fix a mismatch. Check [Render sync](https://infisical.com/docs/integrations/secret-syncs/render) and [Pages sync](https://infisical.com/docs/integrations/secret-syncs/cloudflare-pages) details.
- **Release failed.** Preserve the run ID, revision and last good deployment IDs. Retry only the failed job when the artifact is still valid, the revision remains approved and earlier stages succeeded. Otherwise review the [recovery sequence](../../DEPLOYMENT_INSTRUCTIONS.md#10-operate-recover-and-scale). Never paste raw logs, credentials or environment exports into tickets.
