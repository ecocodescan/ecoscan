// Opt-in write test. Run only against the branch you intend to check.
import { neon } from '@neondatabase/serverless';
import { createRealtimeClient } from '@neon/realtime/client';
import { sealChecks } from '../cloudflare/realtime.mjs';

const { DATABASE_URL, NEON_REALTIME_URL, NEON_REALTIME_SECRET } = process.env;
let client;
let stage = 'configuration';
try {
  const db = decodeURIComponent(new URL(DATABASE_URL).pathname.slice(1));
  const sql = neon(DATABASE_URL);
  const query = await sealChecks(NEON_REALTIME_SECRET, db);
  client = createRealtimeClient({ url: NEON_REALTIME_URL, logLevel: 'silent' });
  stage = 'initial snapshot';
  const subscription = client.subscribe(query);
  await subscription.awaitRows(() => true, 20000);
  console.log('Live snapshot received, rows:', subscription.getSnapshot().data.length);
  stage = 'insert';
  const [insert] = await sql`
    INSERT INTO public.ecoscan_realtime_checks DEFAULT VALUES
    RETURNING id, pg_current_xact_id()::text AS txid
  `;
  console.log('Inserted', insert.id, 'in transaction', insert.txid);
  stage = 'subscriber confirmation';
  await subscription.awaitTxId(insert.txid, 15000);
  const row = subscription.getSnapshot().data.find(item => item.id === insert.id);
  if (!row) throw Error();
  console.log('Subscriber received', row.id, row.created_at.toISOString(), 'transaction', insert.txid);
} catch (error) {
  const code = /^[a-z0-9_]{1,32}$/i.test(error?.code) ? error.code : 'unconfirmed';
  console.error('Realtime check failed during', stage, code);
  process.exitCode = 1;
} finally {
  client?.close();
}
