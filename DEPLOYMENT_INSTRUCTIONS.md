# Deploy and operate EcoScan

The managed pilot uses GitHub Actions, Infisical, Cloudflare Pages Direct Upload, a Render Web Service and a dedicated Neon PostgreSQL database. The current repository is public. The private repository commands below are for a new installation. Use sanitized data for pilot testing. For Podman use [local setup](LOCAL_SETUP.md).

**Operating the existing deployment?** Start with the [security review and certificate inventory](deploy/cloud/SECURITY.md), [Infisical settings and rotation](deploy/cloud/INFISICAL.md) and [release procedure](#8-release-a-reviewed-commit). Skip bootstrap steps and do not recreate the resources.

![Managed pilot showing public traffic and database roles](docs/images/cloud.svg)

## Choose the right entry point

| Starting state | Follow these sections | Stop and check |
|---|---|---|
| First pilot | 1–5, then run `migrate` as described in [section 8](#8-release-a-reviewed-commit) | The direct database has the full ledger through 010 and the runtime grants. |
| Schema ready, no public site | 6–9 | The public version matches the reviewed SHA. A signed-in user can read the organization. |
| Existing pilot | 8 and 10 | Record the current working release and restore point before starting. Recheck the public path afterwards. |
| Scheduled care only | [Operations](operations/README.md) and section 10 | The partition horizon advances without a frontend or API release. |

For local development use [Podman](LOCAL_SETUP.md). For a cluster with a private API Service use [Kubernetes](deploy/kubernetes/README.md). Keep the credentials, connection strings and certificate assumptions of each environment separate.

## 1. Decide what the free profile can support

| Service | Pilot configuration | Limit or upgrade trigger |
|---|---|---|
| [GitHub Free](https://github.com/pricing) | Linux Actions runners and Dependabot | Track private Actions minutes. Private environment protection varies by [plan](https://docs.github.com/en/actions/reference/workflows-and-actions/deployments-and-environments). A manual dispatch and SHA check do not provide independent approval. |
| [Render Free](https://render.com/docs/free) | Single Docker web service with an ephemeral filesystem | Sleeps after 15 minutes without incoming traffic. Wake-up can take about a minute. The workspace shares 750 free instance hours per month. Build, bandwidth and outbound traffic limits also apply. Workers stop while asleep. |
| [Neon Free](https://neon.com/pricing) | Dedicated project, direct verified connections, up to five runtime sessions per instance | Check live plan quotas. The published allowance at review was 100 CU-hours per project per month, 1 GB storage and 5 GB egress. Polling can keep compute awake. |
| [Cloudflare Pages](https://developers.cloudflare.com/pages/platform/limits/) | Static Vue build with a free pages.dev hostname and a small [Pages Function](https://developers.cloudflare.com/pages/functions/advanced-mode/) | [Functions share the Workers Free allowance](https://developers.cloudflare.com/pages/functions/pricing/) of 100,000 requests a day. Static assets bypass the function. |
| [Cloudflare DNS and DDoS](https://developers.cloudflare.com/ddos-protection/) | Optional owned zone for a branded hostname, WAF and finer edge policy | A domain registration is separate. Check plan limits on rules, monitoring, logs and access controls. |

**No-card policy.** Choose the free tiers and leave paid features disabled. Verify the plan, current quotas and billing screen before accepting. If Render or another provider requires card verification, stop there and retain the local profile. Free access cannot be guaranteed for every account. Do not buy an instance or add a card to finish this guide.

**Transport boundary.** The browser and scanner connect to Cloudflare over HTTPS. The Pages Function makes a separate HTTPS request to the fixed Render hostname. [Render terminates TLS](https://render.com/docs/web-services) and forwards HTTP to the Rust listener. Neon uses [verified PostgreSQL TLS](https://neon.com/docs/connect/connect-securely). This path cannot guarantee end-to-end TLS 1.3 or hybrid key exchange. The native CLI still requires TLS 1.3 with X25519MLKEM768 at its first hop. Confirm [Cloudflare hybrid support](https://developers.cloudflare.com/ssl/post-quantum-cryptography/) on the actual hostname before onboarding scanners. Do not weaken the CLI or reuse local signing keys. Use the [strict Kubernetes alternative](deploy/kubernetes/README.md) with a compatible database and verified handshakes if every hop must meet that requirement.

## 2. Record owners and recovery contacts privately

Copy this guide to an ignored file with `cp DEPLOYMENT_INSTRUCTIONS.md operations.local.md` and restrict it with `chmod 600 operations.local.md`. Store the completed inventory in an approved vault. Use vault item names only. Never put passwords, connection URLs containing passwords, recovery codes, tokens, invite codes, private keys or customer records in a Markdown file, issue, chat or screenshot.

| Account or resource | Login or username | Team and resource ID | Vault reference | Backup owner and MFA recovery contact | Review date |
|---|---|---|---|---|---|
| Infisical organization, runtime projects, app connections and OIDC owners | — | — | — | — | — |
| GitHub owner and repository | — | — | — | — | — |
| Render workspace, service and deploy identity | — | — | — | — | — |
| Neon owner, project, region and branch | — | — | — | — | — |
| Neon database and migration role | ecoscan_migrator | — | — | — | — |
| Neon runtime role | ecoscan_runtime | — | — | — | — |
| Cloudflare account, zone and Pages project | — | — | — | — | — |
| Domain registrar and renewal contact | — | — | — | — | — |
| EcoScan organization and initial administrator | — | — | — | — | — |
| Scanner identities, scopes and expirations | — | — | — | — | — |
| Incident contact and backup location | — | — | — | — | — |

Use separate named accounts, phishing-resistant MFA where offered, a second authorized recovery contact and protected recovery codes. Record the canonical UI URL, Render hostname, region, database name, monthly quotas, last successful commit, migration IDs, last restore time and next rotation in the private inventory.

## 3. Prepare GitHub

Keep all four components and the root scripts together. The workflows under `ecoscan-cli/.github` are examples for a standalone checkout. GitHub runs the root [checks](.github/workflows/ci.yml) and [deployment](.github/workflows/deploy.yml). Native cross-platform release builds are outside this profile.

For a new checkout with no Git metadata, use these commands only after deciding who will own the private repository. Skip initialization if it is already a repository.

```bash
git init -b main
git add --dry-run .
# Inspect the proposed paths and run your approved local secret scanner before staging.
git add .
git diff --cached --stat
git diff --cached --name-only
```

Confirm that `dashboard/scripts/certs/` contains the generator sources and that private certificates, local overrides, `.env`, backups, logs, reports and build outputs are absent. Review the public dashboard environment defaults and every example file. The tracked-file guard in CI runs **after** a push. It cannot undo a leaked credential. If review is clean, commit and publish explicitly with an authenticated GitHub CLI.

```bash
git commit -m "Import EcoScan workspace"
gh repo create OWNER/ecoscan --private --source=. --remote=origin --push
```

Replace OWNER with the intended account. Use read-only default workflow permissions, restrict write access, enable dependency alerts and review [Dependabot updates](.github/dependabot.yml). Require pull requests, status checks, review of workflow changes and protected deployment environments where the plan allows. Keep write access owner-only on a free private pilot if protection is unavailable. Anyone who can modify a workflow may be able to access repository secrets. Never run untrusted code with deployment credentials. Avoid raw logs, uploads of the workspace or debug tracing.

## 4. Create the Neon database and roles

1. Create a dedicated project near Render. The Blueprint uses Singapore. Choose a supported stable PostgreSQL version and record it. Local development uses PostgreSQL 19. Confirm migration compatibility with your hosted major version before using real data.
2. Create an empty database named `ecoscan`. Connect to that database as the project administrator. [Create roles with SQL](https://neon.com/docs/manage/roles) to avoid granting the runtime identity inherited administrator privileges. Use the direct endpoint and verified TLS. The example assumes a dedicated, fresh database with the public schema. Review existing grants before applying it to any other database.

```sql
CREATE ROLE ecoscan_migrator LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE;
CREATE ROLE ecoscan_runtime LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE;
REVOKE CREATE ON SCHEMA public FROM PUBLIC;
GRANT CONNECT ON DATABASE ecoscan TO ecoscan_migrator, ecoscan_runtime;
GRANT USAGE, CREATE ON SCHEMA public TO ecoscan_migrator;
GRANT USAGE ON SCHEMA public TO ecoscan_runtime;
CREATE EXTENSION IF NOT EXISTS pgcrypto;
```

3. Set distinct random credentials through a verified interactive psql session using `\password ecoscan_migrator` and `\password ecoscan_runtime`. Keep the administrator separate. Preinstalling pgcrypto lets Liquibase's existing conditional extension statement succeed with limited privileges.
4. Copy the **direct** host of the right branch from Neon Connect. Do not use the hostname containing `-pooler`. The API uses a bounded SQLx pool and session settings. Liquibase needs stable session semantics. Use the direct host with port 5432 and hostname verification.
5. Add the three Neon variables and migration password below. Run the **migrate** operation before creating the Render service. It validates, updates and applies [runtime grants](ecoscan-liquibase/scripts/runtime-grants.sql). Confirm the ordered changelog and the absence of failed locks. If a schema change introduces a table, review grants in the same revision. The API must never own the changelog.

## 5. Configure GitHub Actions

Under repository Settings → Secrets and variables → Actions, add only the values for this pilot. Use repository variables for public identifiers. Configure the project and identity IDs in the [Infisical guide](deploy/cloud/INFISICAL.md). The migration operation needs the Neon variables and its Infisical identity and project.

| Variable | Value |
|---|---|
| `NEON_HOST` | Direct host only, e.g. `ep-your-endpoint.eu-central-1.aws.neon.tech` |
| `NEON_DATABASE` | `ecoscan` |
| `NEON_MIGRATOR` | `ecoscan_migrator` |
| `RENDER_SERVICE_ID` | Service ID beginning with `srv-` |
| `API_ORIGIN` | Exact Render service URL such as `https://ecoscan-api-pilot.onrender.com`, no trailing slash |
| `PUBLIC_ORIGIN` | Exact canonical browser origin, e.g. `https://your-project.pages.dev` or `https://app.example.com`, no trailing slash |
| `PAGES_PROJECT` | Actual Cloudflare Pages project name |
| `CLOUDFLARE_ACCOUNT_ID` | Account ID that owns this project |

Store the following secrets in Infisical. Put the migration password in `ecoscan-migrations` and the other three in `ecoscan-deployment`, under Production at the root.

| Secret | Owner and use |
|---|---|
| `NEON_MIGRATION_PASSWORD` | Only the migration role password for the database step |
| `RENDER_API_KEY` | Use a dedicated key with Services Read and Deploys Run for this workspace. The workflow uses [Render's deploy API](https://api-docs.render.com/reference/create-deploy). |
| `CLOUDFLARE_API_TOKEN` | [Account Settings Read and Cloudflare Pages Edit token](https://developers.cloudflare.com/pages/how-to/use-direct-upload-with-continuous-integration/) restricted to the intended account. No DNS or global API key required. |
| `ECOSCAN_ORIGIN_TOKEN` | Unique random 32-byte value encoded as 64 hex characters. The same secret goes to Render and the Pages production binding. GitHub uses it for the private readiness probe. |

Generate secrets privately in a password manager. Keep JWT signing material and the runtime password out of GitHub. Use different values for every environment. When adding another environment, create separate resources and secret scopes and update the workflow to select an approved environment. This workflow targets one pilot.

## 6. Prepare Pages, DNS and TLS

1. Create a [Direct Upload Pages project](https://developers.cloudflare.com/pages/get-started/direct-upload/) with production branch `main`. With a signed-in Wrangler CLI, use `wrangler pages project create YOUR_PROJECT --production-branch main`. Do not connect a second Git build pipeline. Record the actual pages.dev hostname.
2. In Pages settings add **encrypted production secrets** `ECOSCAN_ORIGIN_TOKEN`, `NEON_DATABASE` and `NEON_REALTIME_SECRET`. Keep them out of previews and every `VITE_*` variable. Redeploy after changing bindings. Configure Functions to fail closed on quota exhaustion where available.
3. For a no-domain pilot use the assigned pages.dev origin. If you already own a domain, import DNS records carefully, preserve mail records and verify nameserver delegation. Associate `app.example.com` in [Pages custom domains](https://developers.cloudflare.com/pages/configuration/custom-domains/) before editing the CNAME. Allow certificate issuance and confirm HTTPS. Set one canonical origin consistently in GitHub and Render. The function rejects requests from other hostnames including previews.
4. Cloudflare handles the public edge certificate. Keep HTTPS redirects enabled, use TLS 1.3 where available and [Full (strict)](https://developers.cloudflare.com/ssl/origin-configuration/ssl-modes/full-strict/) for proxied custom origins. Render manages its onrender.com certificate. The function uses that fixed HTTPS hostname. No separate public API DNS record or uploaded Cloudflare Origin CA key is needed. Keep the Render hostname enabled for this design.
5. On a zone you control, bypass caching for `/api/*`, `/readyz`, `/health*`, `/env-config.js` and `/version.json`. Apply available managed WAF rules and rate limits for authentication and ingestion. Avoid interactive challenges on scanner paths. Verify limits with legitimate payloads. Cloudflare protects traffic entering through its edge. Direct traffic can still reach Render's network. The application rejects untrusted requests before application handlers, except the GET liveness probe. This does not eliminate direct-origin resource exhaustion.

## 7. Prepare Render

Import the [Blueprint](ecoscan-api/deploy/render/render.yaml) from the intended repository, setting the Blueprint path to `ecoscan-api/deploy/render/render.yaml`. Give the GitHub integration access only to this repository. Review the service name and region. If Blueprint creation is unavailable, create a Docker Web Service using the same [Blueprint settings](https://render.com/docs/blueprint-spec), root directory `ecoscan-api`, Dockerfile `./Dockerfile`, context `.`, branch main and auto-deploy off. Disable automatic Blueprint sync if it could apply infrastructure changes outside review. Initial creation can deploy immediately, which is why migration comes first.

| Render input | Value |
|---|---|
| `DATABASE_URL` | `postgresql://ecoscan_runtime:ENCODED_PASSWORD@DIRECT_HOST:5432/ecoscan?sslmode=verify-full`. Percent-encode the password only. |
| `CORS_ALLOWED_ORIGINS` | Exactly `PUBLIC_ORIGIN` from GitHub. Enter its value, without a trailing slash. |
| `JWT_ISSUER` | A stable deployment-specific issuer, e.g. the canonical public HTTPS origin |
| `JWT_AUDIENCE` | A unique identifier such as `ecoscan-pilot` |
| `JWT_SECRET` | Generated by the Blueprint. For manual creation generate an independent high-entropy key of at least 32 bytes. |
| `ECOSCAN_ORIGIN_TOKEN` | The same 64 hex characters as the Pages secret |

Copy all other settings from the Blueprint if creating manually. Keep `APP_ENV=production`, `AUTH_MODE=enforced`, the default `ecoscan_refresh` cookie name, Secure cookies, SameSite Lax and verified database TLS. Never set a global `ECOSCAN_INGEST_API_KEY`, demo seed, local certificate paths or startup migrations. The explicit `RENDER_MANAGED_INGRESS` profile requires Render's [built-in marker](https://render.com/docs/environment-variables), disables the application TLS listener and serves HTTP only behind the provider ingress. Node and nginx are absent from this API image.

Use `/healthz` for Render liveness. The workflow checks database readiness separately. Save only the service ID and URL as GitHub variables. Store the deployment API key in Infisical under `ecoscan-deployment` → Production. Configure [runtime sync](deploy/cloud/INFISICAL.md#exact-sync-settings) separately. Check the service's branch and that automatic deploys remain disabled.

## 8. Release a reviewed commit

![Release stages](docs/images/release.svg)

In Actions → Deploy pilot → Run workflow choose main, select the operation and paste the complete 40- or 64-character SHA at the tip of main. Review the revision and recovery point before dispatch. A stale SHA is rejected. The workflow serializes operations. Avoid queuing multiple pending releases. Run `verify` before updating a live pilot. Capture the last good revision and restore point before `release`, then repeat the [transport and browser checks](deploy/cloud/SECURITY.md#repeat-the-checks).

| Operation | Effect |
|---|---|
| `verify-oidc` | Test Infisical access, protected API readiness and the migration ledger without changing data. |
| `verify` | Also inspect Render and Pages with the deployment keys. |
| `migrate` | Run shared checks, build the Liquibase image, validate, update and grant runtime access. Use for initial database setup. |
| `release` | Run checks, build API-mode assets, validate the Render target, update the database, deploy the exact Git SHA, await live status, check readiness and direct access rejection, then publish Pages. The final step checks the public commit, readiness and OpenAPI paths. |
| `partitions` | Run the owner-only partition function for six months ahead. No application deploy or data deletion. |

The [shared checks](.github/workflows/ci.yml) include Rust format, Clippy, locked tests, OpenAPI parity, dashboard build, offline Pages routing tests, unit tests, consumer contracts and npm audit. They do not replace browser, live API, migration compatibility, workload or recovery testing. Run those against disposable environments before trusting the system with real data. Never invoke local installers on a hosted database.

### Diagnose the verification step

The [public verification script](deploy/cloud/verify-pages.mjs) makes three successive reads without following redirects. Work from the first failed check. A homepage that renders successfully tests only static asset delivery.

| Read on the canonical public origin | Expected result | If it fails |
|---|---|---|
| `/version.json` | `commit` equals the reviewed Git SHA | Check the Pages project, production branch and deployment status before changing Render. |
| `/readyz` | JSON `status` is `ready` | Inspect the Pages binding, exact public and API origins, Render readiness and database grants. A cold service can delay the response. |
| `/api/v1/openapi.json` | `paths` contains `/api/v1/scans` | Inspect invocation routes and the deployed API revision. HTML here usually means the frontend handled the request. |

These checks cover routing and basic readiness. Complete the signed-in and scan checks below before inviting pilot users. If Pages fails after Render succeeds, the database and API may already have advanced. Follow the recovery sequence in section 10.

## 9. Provision the first identity and scanner

Production requires invitations even for the first administrator. Generate a random single-use code of at least 32 bytes privately. Compute the SHA-256 hex digest over the exact code without a trailing newline. Store only the digest in PostgreSQL. Use the migration owner and a parameterized client as described in the [API identity guide](ecoscan-api/ARCHITECTURE.md). With interactive psql, use the following inputs.

```sql
\prompt 'Organization slug (lowercase): ' org
\prompt 'Administrator email: ' email
\prompt '64-character SHA-256 digest: ' digest
INSERT INTO registration_invites(org_slug,email_lower,token_hash,role,expires_at)
VALUES (:'org',lower(:'email'),:'digest','org_admin',now()+interval '1 hour');
```

Deliver the original code privately. Register on the canonical dashboard using the exact organization and email. Confirm login, refresh, revocation, logout, empty-state behavior and read-only permissions. Create a short-lived, scoped ingestion key for each CI workload. Bind `ECOSCAN_API_TOKEN` from its vault and set `ECOSCAN_API_URL` to the **public dashboard origin**. Remove any local `ECOSCAN_API_CA_CERT` override. Use `ecoscan doctor --online` first to wake a sleeping service. Review the payload with `--metadata-preview` and only then publish approved metadata.

```bash
ecoscan scan . --publish --api-strict --org acme --team Platform --service payments \
  --carbon --requests 500000 --profile gcp-europe-west2 --redact-paths --redact-git
```

Replace the organization, profile and traffic with real values. Check one durable receipt and the eventual dashboard rollup. The scanner's first call may time out on a cold start. Retry the same retained payload and idempotency key when the outcome is unknown. Do not point local test suites at public URLs.

## 10. Operate, recover and scale

| When | Procedure |
|---|---|
| Each release | Capture the previous Render deployment, Pages deployment, commit, Liquibase IDs and database restore point. Review migration locks and compatibility with the previous API. Keep the previous UI working during rollout. |
| Daily during pilot use | Check Render restarts, memory and response errors, Cloudflare function errors and requests, Neon storage, CU-hours, egress and connection usage. Inspect queued and failed scan jobs and the age of rollups. Avoid constant uptime probes that keep a free service awake. |
| Monthly | Run the partitions operation. Check default partitions and migration status using [database operations](ecoscan-liquibase/ARCHITECTURE.md). Review grants, scanner scopes and access logs. Set budget alerts before 70%, 85% and 95% of quota wherever supported. |
| Quarterly and after major schema changes | Restore an encrypted backup into an isolated database, verify data integrity and record recovery time and data loss against agreed targets. Review access, rotate credentials, check certificate renewal and remove departed operators. |
| Incident | Pause releases and ingestion if necessary. Revoke exposed tokens at their provider, rotate dependent secrets, preserve sanitized evidence, identify affected tenants and communicate through the agreed incident channel. |

**Backup and restore.** Confirm the actual [Neon restore window](https://neon.com/docs/introduction/branch-restore) in your plan. Keep encrypted independent backups under an approved retention policy. From a trusted host with an appropriately privileged backup role, verified connection settings and a protected password file, use `pg_dump --format=custom --no-owner --no-acl --file=BACKUP_PATH` onto encrypted storage. Match the client major version to PostgreSQL. Restore only into a separate blank database with `pg_restore --exit-on-error --no-owner --no-acl --dbname=RESTORE_DATABASE BACKUP_PATH`. Reapply role grants, confirm ownership, compare schema history and tenant counts, and verify a representative scan and session revocation before cutover. Never put dumps in Git or Actions artifacts.

**Release recovery.** If migration fails, stop and inspect the changelog and lock owner. Never clear a live lock. If Render fails, Pages remains unchanged. If the new API went live but readiness failed, review the runtime grants, schema version and connection settings immediately. The previously deployed UI can still reach that new API. Correct the issue or select the prior compatible Render deployment. If the UI fails after publication, use [Pages rollback](https://developers.cloudflare.com/pages/configuration/rollbacks/) and verify the previous release. Application rollback does not revert database changes. Prefer a reviewed corrective migration. For data loss, stop writes, restore separately, reconcile changes and update the runtime and migration destinations together. Reconcile Git with the recovered state before the next release.

**Rotation.** Follow the [Infisical rotation and recovery procedure](deploy/cloud/INFISICAL.md#rotation-and-recovery). Coordinate the three copies of the origin token. Check the sync status and the running release separately. Keep credentials out of repository variables and source control.

**Capacity decision.** At 10,000 repositories and one to ten scans each day, plan for 10,000–100,000 scans per day, approximately 0.12–1.16 per second on average. A synchronized ten-minute window at the upper volume is about 167 scans per second. With one request per scan, the high scenario alone consumes the Functions free daily allowance. Batch only within API size and count limits. At 10 KiB per stored scan, 100,000 scans already approach 1 GiB a day before indexes, findings and backups. Measure real storage, queue lag and p95 latency. Use always-on API capacity, private or restricted connectivity where supported, tested backups, monitored workers, separate staging and production, independently approved deployments, a larger database and an edge plan sized to measured demand before expanding. No service-level or production capacity claim follows from this setup.
