# Deployment

## Cloudflare Pages

Use the [managed runbook](../DEPLOYMENT_INSTRUCTIONS.md) and [release workflow](../.github/workflows/deploy.yml). The workflow sets API mode and a same-origin base before Vite builds. The [packaging step](scripts/pages.mjs) adds a commit marker, runtime config, invocation routes and the [Pages Function](cloudflare/edge.mjs). The function reads its secret at runtime. Only the canonical hostname may call it. Deploying an ordinary Vite build alone would omit the proxy and can select local mock defaults.

![Managed hosting](../docs/images/cloud.svg)

## Container profiles

Use Podman for the standalone and integrated profiles. The standalone installer accepts `VITE_MOCK_PROFILE`. The root installer starts PostgreSQL, Liquibase, the Rust API and the dashboard, and intentionally wipes its local data on startup.

nginx runs as UID 101. The entrypoint writes runtime browser configuration and header snippets under `/tmp`, serves the config at `/env-config.js` without caching, and reads the mounted web certificate and public CA. The combined Compose profile and the [Kubernetes deployment](../deploy/kubernetes/dashboard.yaml) use a read-only root filesystem. Writable mounts are required at `/tmp`, `/var/cache/nginx` and `/etc/nginx/certs`.

For Kubernetes use the integrated image, set `VITE_DATA_MODE=api` and `VITE_API_BASE_URL=/`, and retain the internal API Service name in certificate SANs. Supply the leaf certificate, key and public trust bundle through the deployment's secret and configuration mounts. Replace placeholder registry references with immutable image digests. Keep CORS origins restricted to the intended HTTPS sites. The liveness endpoint is `/healthz`. The integrated readiness endpoint is `/readyz`.

Run `npm run supply-chain` against an existing local image during release validation. This writes a CycloneDX package inventory and requests an npm audit and Trivy image scan. Set `TRIVY_IMAGE` to an approved immutable scanner reference. Do not publish secrets, local certificates, test accounts or exports in images or build artifacts.

External delivery adapters, scheduled reporting and enterprise identity-provider browser flows require separate service configuration and implementation.
