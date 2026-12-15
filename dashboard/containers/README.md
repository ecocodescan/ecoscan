# Dashboard containers

These nginx images cover local execution and the Kubernetes profile. A static frontend hosting service serves the compiled assets and needs a separate API route.

![Local Podman integration](../../docs/images/local.svg)

[Local runbook](../../LOCAL_SETUP.md) · [Deployment instructions](../../DEPLOYMENT_INSTRUCTIONS.md)

The standalone `Dockerfile` uses `app/nginx.conf` and the sample dataset. The integrated `Dockerfile.e2e` uses `e2e/nginx.e2e.conf` and proxies to the authenticated API. Both run nginx as a non-root user. `app/40-ecoscan-env.sh` creates runtime configuration and TLS includes. Only the local demo can create an ephemeral CA inside the image at startup.

Run `../install.sh up` for the mock dashboard or `../../install.sh up` for the complete disposable stack. Run `../scripts/test-browser.sh mock`, `api` or `ct` from this directory for browser checks. The browser container receives the public server certificate for SPKI pinning. The root CA key stays outside the images.

## Review container definitions

Run `../../ecoscan-cli/target/release/ecoscan scan . --coverage --no-history` from this directory to inspect Dockerfiles and Containerfiles, including `e2e/playwright.Containerfile`. The scan reads build instructions without building images.
