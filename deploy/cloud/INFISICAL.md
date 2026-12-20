# EcoScan deployment credentials

GitHub Actions exchanges a signed GitHub OIDC token for a five-minute Infisical session. The runner needs no permanent Infisical key. Keep all secrets at the root of their intended environment. Give each machine identity the viewer role only on its assigned project. Viewer access can include other environments in that project, so keep unrelated credentials separate.

| Infisical project | Environment | Contents | Consumer |
|---|---|---|---|
| `ecoscan-deployment` | prod | `ECOSCAN_ORIGIN_TOKEN`, `RENDER_API_KEY`, `CLOUDFLARE_API_TOKEN` | Deploy pilot |
| `ecoscan-migrations` | prod | `NEON_MIGRATION_PASSWORD` | Deploy pilot and optional partition maintenance |
| `ecoscan-api` | prod | Runtime `DATABASE_URL`, `JWT_SECRET`, `ECOSCAN_ORIGIN_TOKEN` | Render environment |
| `ecoscan-edge` | prod | `NEON_DATABASE`, `NEON_REALTIME_SECRET`, `ECOSCAN_ORIGIN_TOKEN` | Encrypted Pages production bindings |
| `ecoscan-database` | prod | Owner connection strings | Database administrators only |
| `ecoscan-development` | dev | Local Compose settings | Local developers |

## Trust settings

Use issuer `https://token.actions.githubusercontent.com` and audience `https://app.infisical.com`. Bind the repository name, numeric repository ID and owner ID, `refs/heads/main`, and the exact `OWNER/REPO/.github/workflows/FILE.yml@refs/heads/main` workflow reference. For deploy.yml also require the `workflow_dispatch` event. Update bindings deliberately after a transfer or rename.

Set repository variables `INFISICAL_DEPLOY_PROJECT` and `INFISICAL_MIGRATION_PROJECT` to the two project IDs. Set `INFISICAL_DEPLOY_IDENTITY` and `INFISICAL_MIGRATION_IDENTITY` to the corresponding deploy.yml identity IDs. Use a separate operations.yml identity in the migrations project for `INFISICAL_MAINTENANCE_IDENTITY`. Scheduled changes require `ECOSCAN_PARTITIONS=enabled`.

Treat anyone who can modify main or workflow settings as a deployment administrator. Protect main and require independent review of deployment workflows and scripts before expanding write access.

## Check access

1. Dispatch **Deploy pilot** on main with the reviewed tip SHA and `verify-oidc`. This reads the origin token for a protected readiness probe and the migration credential for a read-only ledger and lock check. It skips provider deployment keys.
2. Create a [Render API key](https://render.com/docs/api-keys) scoped to the workspace with Services Read and Deploys Run. Create a [Cloudflare token](https://developers.cloudflare.com/pages/how-to/use-direct-upload-with-continuous-integration/) scoped to the account with Account Settings Read and Cloudflare Pages Edit. Store both in `ecoscan-deployment`. Never use personal CLI login tokens.
3. Dispatch `verify` to check both provider keys, service configuration, Pages domain, production bindings and preview isolation. Read-only probes cannot prove write access. Use `release` only when ready to run migrations and publish.

## Rotation

Changing a vault entry alone does not update an existing Render service or Pages deployment. Apply each runtime project to its corresponding destination and redeploy when needed. For automatic sync, use separate project-scoped [Render](https://infisical.com/docs/integrations/app-connections/render) and [Cloudflare](https://infisical.com/docs/integrations/app-connections/cloudflare) connections. Keep environment-write credentials out of CI. Review destination differences, preserve unrelated settings and disable automatic deletion.

Coordinate origin-token rotation across all three projects and both services during a maintenance window. Verify the private readiness probe and public routing afterwards. Restore the previous working bindings together if rollout fails, unless the old credential was compromised. Revoke replaced keys after verification and rotate compromised credentials immediately.
