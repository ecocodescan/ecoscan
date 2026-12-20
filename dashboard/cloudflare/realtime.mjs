import { createRealtime, rawSql } from '@neon/realtime/server';

// Shared operational metadata only. No user-provided SQL, filters or database names.
const checks = rawSql(
  'SELECT id, created_at FROM public.ecoscan_realtime_checks ORDER BY created_at DESC, id DESC LIMIT 5'
);

export function sealChecks(secret, db) {
  return createRealtime({ secret, db }).seal({ query: checks });
}
