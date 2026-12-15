// Default empty runtime environment overrides for local Vite dev/test.
// In Podman Alpine containers, containers/app/40-ecoscan-env.sh overwrites
// /usr/share/nginx/html/env-config.js at container startup with container env vars.
window.__ECOSCAN_ENV__ = window.__ECOSCAN_ENV__ || {};
