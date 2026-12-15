# Dashboard security

Browser sessions use an in-memory access token and the API refresh cookie. The workspace caches results by organization, user, operation and arguments. Session changes clear cached results. The server independently authorizes protected operations.

- The API enforces permissions for keys, audit logs, findings, policy settings and team ownership. Hiding a UI action is only a usability aid.
- Generated key values appear once and are excluded from browser reports. Capture them in the intended secret manager and dismiss the value. Rotation invalidates the previous value immediately.
- Saved links and recent links use browser session storage scoped to the active identity. Search terms and filters in URLs can be retained in browser history. Avoid entering secrets in filters.
- Treat exports as sensitive organization data. The CSV encoder escapes quotes, line breaks and spreadsheet formula prefixes. Access and retention controls for downloaded files are the operator's responsibility.
- Browser diagnostics retain counts and timings in memory. They do not transmit exception text or request bodies. nginx access logs omit URL query strings.
- Keep strict hybrid TLS and a dedicated trust root for Podman. The [Pages and Render profile](../DEPLOYMENT_INSTRUCTIONS.md) uses provider-managed TLS, one allowlisted origin and a server-side secret to authenticate the proxy. Browser configuration is public. Only supply a public API URL and client settings.
- Review the [administration guide](docs/administration.md) and [deployment guide](DEPLOYMENT.md) before production use.
