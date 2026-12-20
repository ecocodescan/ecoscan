# EcoScan managed deployment security review

**Reviewed 20 December 2026 UTC** · [Live dashboard](https://ecoscan-dashboard.pages.dev) · [Release 1c6f0f7a](https://github.com/ecocodescan/ecoscan/commit/1c6f0f7afee69dc87fadccc54b6f824b08ce8c042afc064a0a70e46f05a103f4)

**Decision — suitable for a controlled pilot with sanitized data.** Public web connections and the database connection use verified TLS. Render ends HTTPS at its load balancer and forwards HTTP to the Rust service. The architecture does not provide certificate protection on every hop or mutual TLS between workloads.

The release uses several well-established controls. Before broad production use, address change approval, access to production credentials, recovery testing and monitoring. This review covers the managed pilot. The local Podman stack, Kubernetes manifests, and unpublished Realtime changes have different security properties.

## Where TLS starts and stops

```mermaid
flowchart LR
  B[Browser] -->|HTTPS| P[Cloudflare Pages]
  C[EcoScan CLI] -->|HTTPS| P
  P -->|API routes| F[Pages Function]
  F -->|Separate HTTPS request with origin token| L[Render ingress]
  L -->|HTTP inside Render| A[Rust API]
  A -->|PostgreSQL TLS verify-full| N[(Neon)]
  M[GitHub migration job] -->|PostgreSQL TLS verify-full| N
```

| Connection | Evidence and limits |
|---|---|
| Browser → Pages | The browser validates the public server certificate. HTTP at the site root returned 301 to the same host over HTTPS. The login page sent one year of HSTS and a content security policy. |
| CLI → Pages | The [native client](../../ecoscan-cli/src/api_client.rs) restricts its first connection to TLS 1.3 and X25519MLKEM768. Its online health check passed with public trust roots. This establishes first-hop compatibility only. |
| Pages Function → Render | The [published function](https://github.com/ecocodescan/ecoscan/blob/1c6f0f7afee69dc87fadccc54b6f824b08ce8c042afc064a0a70e46f05a103f4/dashboard/cloudflare/edge.mjs) uses the fixed HTTPS origin and rejects upstream redirects. The origin token authenticates the proxy at the application layer. Live routing worked. The exact TLS handshake inside Cloudflare was not observed. |
| Render ingress → Rust | [Render documents HTTP forwarding](https://render.com/docs/web-services). The live configuration matches the [Blueprint](../../ecoscan-api/deploy/render/render.yaml) with managed ingress enabled and application HTTPS disabled. The provider handles the public certificate. The Rust listener receives plaintext HTTP, including credentials. |
| Rust → Neon | The [SQLx client](../../ecoscan-api/src/infrastructure/db.rs) applies `VerifyFull`. Live `/readyz` reported `dbSslMode=verify-full` and executed a [schema and privileges query](../../ecoscan-api/src/infrastructure/postgres_repo.rs). A separate read-only session with the runtime role negotiated TLS 1.3 to the same direct endpoint. This was a separate connection from the service pool. |
| GitHub → Neon | [psql](database.sh) and [Liquibase](../../ecoscan-liquibase/scripts/entrypoint.sh) require `verify-full` with a CA bundle. The migration and ledger checks passed. [PostgreSQL verification](https://www.postgresql.org/docs/current/libpq-ssl.html) checks both the certificate chain and the server name. |
| GitHub, Infisical and provider APIs | HTTPS endpoints passed the client checks below. [OIDC and sync configuration](INFISICAL.md) controls authorization. Provider-internal links, storage encryption and every runner connection were outside this observation. |

**If every hop must use TLS**, choose an ingress and workload configuration that supports verified TLS to the backend or TLS passthrough. For mutual TLS, both peers must verify each other's identity. Test the chosen design in staging. Enabling the Rust HTTPS listener alone would break Render's HTTP forwarding. A custom domain or a new public certificate would leave this boundary unchanged.

## Certificate inventory

An independent Node 26 client validated the chain and hostname using its trusted roots and negotiated TLS 1.3 with each endpoint. These are observed leaf certificates in UTC. Issuer names and renewal dates can vary by client, location and rotation. Do not pin these leaf certificates or interpret the sample as proof that older protocols are disabled.

| Endpoint | Issuer common name | Leaf expiry, UTC |
|---|---|---|
| `ecoscan-dashboard.pages.dev` | YE2 | 2027-03-20 02:21 |
| `ecoscan-api-pilot.onrender.com` | WE1 | 2027-02-17 22:53 |
| Neon direct endpoint, runtime and migrations | YE1 | 2027-03-09 22:26 |
| `app.infisical.com` | Amazon RSA 2048 M04 | 2027-02-08 23:59 |
| `api.github.com` | Sectigo Public Server Authentication CA DV E36 | 2027-01-25 23:59 |
| `token.actions.githubusercontent.com` | YR1 | 2027-02-04 23:27 |
| `api.render.com` | WE1 | 2027-03-07 12:47 |
| `api.cloudflare.com` | WE1 | 2027-03-10 01:01 |

Both public roots redirected HTTP to HTTPS. The direct Render root returned 404 over HTTPS without HSTS. Browser traffic should use Pages. The API response through Pages sent HSTS with `includeSubDomains` and `private, no-store`. Public server certificates authenticate servers. Separate application tokens, sessions and database roles authenticate clients.

## How a release reaches production

1. **Review.** [Workspace checks](../../.github/workflows/ci.yml) run on pull requests and pushes to main. They check tracked private files, Rust formatting, Clippy, tests, API contract parity, dashboard build, routing, bundle budget, consumer contracts and dependency audit. [Dependabot](../../.github/dependabot.yml) schedules version updates.
2. **Authorize.** An operator runs [Deploy pilot](../../.github/workflows/deploy.yml) on main with an explicit operation and full revision. Releases are serialized. A SHA match confirms the selected revision. It does not establish independent review.
3. **Prepare.** The workflow runs checks and builds the API-mode Pages artifact without deployment credentials. A separate job checks Render readiness, the service target and production-only Pages bindings. A successful read cannot establish permission to upload.
4. **Migrate.** The database job rechecks main, obtains the migration credential via OIDC, validates and applies Liquibase changes, then applies runtime grants. The runtime role could insert scans but could neither update the changelog nor create objects in the public schema in the sampled permission checks.
5. **Deploy.** Render builds the selected commit. The workflow verifies the live SHA, readiness and rejection of direct API access. Pages consumes the prepared artifact and checks version, readiness and the scans contract through the public hostname. Render and Pages build or publish separately. A partial rollout is possible.
6. **Record.** Keep the workflow link, previous good revision, backup or restore point, migration results and browser outcomes in the release record. Use the [recovery procedure](../../DEPLOYMENT_INSTRUCTIONS.md#10-operate-recover-and-scale) if any gate fails.

### Evidence from this release

- The [release workflow](https://github.com/ecocodescan/ecoscan/actions/runs/50577216157) passed on attempt two. The first Pages upload failed with 403. A signed-in operator session published the checked artifact, then the corrected Pages token enabled a successful GitHub retry. Render and Pages reported the same revision.
- [Post-sync verification](https://github.com/ecocodescan/ecoscan/actions/runs/50579035792) passed authorization, provider preflight and the Neon ledger check. Both Infisical syncs reported success. A temporary value verified automatic Render propagation and cleanup. See the [sync record](INFISICAL.md#verification-record).
- Desktop and mobile Chromium loaded the sign-in screen in API mode with mock fallback disabled. The public revision, database-backed readiness and API schema returned 200. A missing session returned 401, a disallowed browser origin returned 403 and a direct request to Render's API schema returned 404.
- The production checks did not create users, publish a tenant scan, test recovery or exercise the local Realtime feature. Successful deployment alone cannot establish those outcomes.

## Production readiness decisions

The comparison uses [OWASP transport guidance](https://cheatsheetseries.owasp.org/cheatsheets/Transport_Layer_Security_Cheat_Sheet.html), [GitHub's secure-use recommendations](https://docs.github.com/en/actions/reference/security/secure-use) and the [NIST Secure Software Development Framework](https://csrc.nist.gov/pubs/sp/800/218/final) as review criteria. It is a point-in-time engineering assessment, with no formal compliance or penetration-test claim.

| Priority and owner | Observed control or gap | Evidence needed to close it |
|---|---|---|
| Before sensitive data · repository owner | The repository is public. Default workflow permissions are read-only and secret scanning and push protection are enabled. Main is unprotected by operator choice. No GitHub production environment or required reviewer was configured. | Require [protected changes](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-protected-branches/about-protected-branches), passing CI and review of workflow and deployment code. Gate credentialed jobs with a [production environment](https://docs.github.com/en/actions/reference/workflows-and-actions/deployments-and-environments). Bind OIDC claims to the approved context and test with an authorized reviewer. |
| Before sensitive data · platform owner | OIDC sessions last five minutes. Provider tokens persist. Deployment credentials were copied from development and the original entries were retained. The Render connection is organization-scoped. Maintenance shares the migration database role. | Inventory readers and consumers, issue separate least-privilege credentials, validate replacements, then revoke redundant copies with owner approval. Limit connection use to the API project and give maintenance only the necessary database grants. |
| Before sensitive data · security owner | TLS ends at Render ingress. Origin authentication uses a shared token. | Record acceptance of the provider trust boundary or validate an alternative where backend TLS is enforced. Document MFA, recovery contacts and a credential rotation exercise. |
| Before onboarding · application owner | Public smoke checks pass. Authenticated onboarding and tenant separation remain unverified on this deployment. | In an isolated environment with synthetic data, exercise invitation, login, refresh, authorization, revocation, scan receipt, rollup, and logout. Retain sanitized evidence. |
| Before reliance on availability · operations owner | One free Render instance can sleep. No independent restore drill, alert delivery or failover was verified. Reporting and scheduled partition switches were off. | Set recovery time and data-loss targets. Demonstrate an isolated restore, alert delivery and a partition maintenance schedule. Monitor latency, failures, sync age, queue age, certificate expiry and capacity. |
| Next hardening cycle · release owner | Deployment actions are pinned to full SHAs. Container base images use tags. No signed build provenance or enforced artifact verification was demonstrated. | Pin image digests with an update process, scan images and dependencies, produce an inventory and verify artifact provenance before promotion. Recheck main before each publication if it can advance during the run. |

## Repeat the checks

Run from the repository root with Node 26. The [read-only script](verify-transport.mjs) checks the fixed pilot hosts and public control endpoints. It makes no authenticated requests. It can wake a sleeping service.

```sh
node deploy/cloud/verify-transport.mjs
```

To include the PostgreSQL handshake, use the hostname only. Supply the full revision from the last successful deployment, which can differ from the current main tip. This example targets the audited release. Replace the revision after a new release.

```sh
NEON_HOST="$(gh variable get NEON_HOST --repo ecocodescan/ecoscan)" &&
  test -n "$NEON_HOST" &&
  NEON_HOST="$NEON_HOST" \
  EXPECTED_SHA=1c6f0f7afee69dc87fadccc54b6f824b08ce8c042afc064a0a70e46f05a103f4 \
  node deploy/cloud/verify-transport.mjs
```

For the native client, use the public URL without a custom local CA. This command sends a health request only.

```sh
env -u ECOSCAN_API_CA_CERT ECOSCAN_API_URL=https://ecoscan-dashboard.pages.dev \
  cargo run --locked --manifest-path ecoscan-cli/Cargo.toml -- doctor --online
```

For provider permissions and migration state, run **Deploy pilot → verify** on the reviewed main tip. For browser tests, use a clean profile and confirm the expected login screen, revision, and API response statuses above. Keep destructive test suites on disposable infrastructure.

**When a certificate check fails**, pause the release. Check DNS, system time, hostname, CA bundle, provider status and renewal. The script warns below 14 days. Investigate a warning before expiry and repeat after renewal. Never bypass verification or switch PostgreSQL to a less strict mode. Record timestamp, endpoint label, expiry, result and corrective action without storing credentials or raw headers.
