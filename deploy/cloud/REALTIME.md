# Ecoscan live database checks

The Administration panel shows the five newest checks across the installation. Each check contains only a random UUID and a database timestamp. Keep tenant data out of this table. The Pages Function verifies the current admin session through Render before sealing the fixed query and again at renewal. Only the server can issue a subscription. The browser holds the short-lived result in memory.

## Set up a Neon branch

1. From the repository root, install the config dependencies with `npm ci`. Verify the linked project and branch with `neon status` and review `neon config plan` before running `neon deploy`.
2. Run `neon env pull --file .env.local --service postgres --service realtime`. Keep the explicit file flag because a service-filtered pull can otherwise write production settings into Compose's `.env`.
3. Apply [realtime.sql](realtime.sql) once in the selected database using the Neon SQL editor or a direct connection. This optional table is independent of the API's Liquibase migrations.

## Enable the dashboard

* Set the GitHub Actions variable `NEON_REALTIME_URL` to the public WebSocket URL. The Pages packaging step allows that exact origin in the browser's connection policy. Leaving the variable empty hides the panel.
* Bind the database name `NEON_DATABASE`, `NEON_REALTIME_SECRET` and `ECOSCAN_ORIGIN_TOKEN` as encrypted Pages production secrets. Keep all three out of previews. Keep database connection strings out of Pages and browser builds.
* Once the public hostname is known, set `preview.realtime` in [neon.ts](../../neon.ts) to `{ allowedOrigins: ["https://your-app.example"] }` using the actual dashboard origin. Review the plan and apply it. Update the allowed origins when changing domains.
* Release the dashboard and API using the [deployment workflow](../../.github/workflows/deploy.yml). Sign in as an organization or platform administrator and open **Administration → Database checks**.

## Verify a real write

With dashboard dependencies installed and the correct branch credentials in the root `.env.local`, run the following from the repository root in a shell without overriding Neon environment variables.

```sh
cd dashboard
node --env-file=../.env.local scripts/check-realtime.mjs
```

Each run waits for a live snapshot, inserts **one persistent check**, waits for its transaction ID, and compares the subscriber's UUID with the inserted UUID. A timeout after insertion can leave the row in place. This command runs independently of the browser and never runs in CI. An open panel should display the same check without refreshing.
