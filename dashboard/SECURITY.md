# Dashboard security

Browser sessions use an in-memory access token and the API refresh cookie. The workspace caches results by organization, user, operation and arguments. Session changes clear cached results. The server independently authorizes protected operations.

- The API enforces permissions for keys, audit logs, findings, policy settings and team ownership. Hiding a UI action is only a usability aid.
- Generated key values appear once and are excluded from browser reports. Capture them in the intended secret manager and dismiss the value. Rotation invalidates the previous value immediately.
- Saved links and recent links use browser session storage scoped to the active identity. Search terms and filters in URLs can be retained in browser history. Avoid entering secrets in filters.
- Treat exports as sensitive organization data. The CSV encoder escapes quotes, line breaks and spreadsheet formula prefixes. Access and retention controls for downloaded files are the operator's responsibility.
- Browser diagnostics retain counts and timings in memory. They do not transmit exception text or request bodies. nginx access logs omit URL query strings.
- Keep strict hybrid TLS and a dedicated trust root for Podman. The [Pages and Render profile](../DEPLOYMENT_INSTRUCTIONS.md) uses provider-managed TLS, one allowlisted origin and a server-side secret to authenticate the proxy. Browser configuration is public. Only supply a public API URL and client settings.
- Review the [administration guide](docs/administration.md) and [deployment guide](DEPLOYMENT.md) before production use.

## Trace a session

![Live resources use the organization, email, operation and arguments of the signed-in user.](../docs/images/queries.svg)

On reload the access token is gone. The [store](src/stores/telemetry.ts) attempts to restore the session through the browser-managed cookie. The [client](src/api/client.ts) coordinates a refresh after an eligible 401 and retries once if a token is available. On logout or an identity change, cached resources must no longer be visible. An API key is reserved for publishing and cannot replace a browser login.

## Review a release with disposable users

| Exercise | What to confirm |
|---|---|
| Sign in as a viewer and open Teams | Read-only navigation works. The server still checks management operations independently. |
| Sign out, then sign in to another organization | Previously opened resources, saved links and recent items do not appear under the new identity. |
| Create a temporary scoped key as an administrator | The value is displayed once. Dismiss it and verify reports and diagnostics omit it. Revoke it after the check. |
| Export a sample report | Inspect its scope and selected fields. Keep the downloaded file private even when spreadsheet prefixes have been escaped. |

Run the [integrated browser suite](playwright/e2e/integrated.spec.ts) for session behavior and the [edge tests](cloudflare/edge.test.mjs) for forwarded headers, cookies and redirects. Use redacted reproductions when reporting failures. Raw browser traces can carry credentials even if the visible page does not.
