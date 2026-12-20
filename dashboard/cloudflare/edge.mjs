import { sealChecks } from './realtime.mjs';

// Pages serves static files directly. Only the routes in _routes.json invoke this function.
// The release step substitutes validated public origins. The token lives in Pages secrets.
const forwarded = [
  'accept', 'authorization', 'content-type', 'idempotency-key', 'if-none-match',
  'origin', 'x-ecoscan-api-key', 'x-ecoscan-org'
];
const deny = (status) => new Response(null, { status, headers: { 'cache-control': 'no-store' } });

export function createEdge(site, api) {
  return {
    async fetch(request, env) {
      const url = new URL(request.url);
      const origin = request.headers.get('origin');
      if (url.origin !== site || (origin !== null && origin !== site)) return deny(403);
      if (!url.pathname.startsWith('/api/v1/') && !['/health', '/healthz', '/readyz'].includes(url.pathname)) {
        return deny(404);
      }
      if (!/^[a-f0-9]{64}$/i.test(env.ECOSCAN_ORIGIN_TOKEN ?? '')) return deny(503);

      const target = new URL(api);
      target.pathname = url.pathname;
      target.search = url.search;
      const headers = new Headers();
      for (const name of forwarded) {
        if (request.headers.has(name)) headers.set(name, request.headers.get(name));
      }
      const cookie = request.headers.get('cookie')?.split(';').map(v => v.trim())
        .find(v => v.startsWith('ecoscan_refresh='));
      if (cookie && url.pathname.startsWith('/api/v1/auth/')) headers.set('cookie', cookie);
      headers.set('x-ecoscan-origin', env.ECOSCAN_ORIGIN_TOKEN);

      try {
        if (url.pathname === '/api/v1/realtime/checks') {
          if (request.method !== 'POST') return deny(405);
          if (!env.NEON_REALTIME_SECRET || !env.NEON_DATABASE) return deny(503);
          const session = request.headers.get('x-ecoscan-session');
          const authorization = headers.get('authorization');
          if (!session || !authorization?.startsWith('Bearer ')) return deny(401);
          const profile = await fetch(new URL('/api/v1/auth/me', api), {
            headers: { authorization, 'x-ecoscan-origin': env.ECOSCAN_ORIGIN_TOKEN },
            redirect: 'manual', cf: { cacheEverything: false, cacheTtl: 0 }
          });
          if (!profile.ok) return deny([401, 403].includes(profile.status) ? profile.status : 502);
          const user = await profile.json();
          if (!user.authenticated || user.sessionId !== session ||
              !['org_admin', 'platform_admin'].includes(user.role)) return deny(403);
          return Response.json(await sealChecks(env.NEON_REALTIME_SECRET, env.NEON_DATABASE), {
            headers: { 'cache-control': 'private, no-store' }
          });
        }
        const upstream = await fetch(target, {
          method: request.method, headers, body: request.body, redirect: 'manual',
          cf: { cacheEverything: false, cacheTtl: 0 }
        });
        if (upstream.status >= 300 && upstream.status < 400 && upstream.status !== 304) return deny(502);
        const response = new Response(upstream.body, upstream);
        response.headers.set('cache-control', 'private, no-store');
        response.headers.delete('x-ecoscan-origin');
        return response;
      } catch {
        return deny(502);
      }
    }
  };
}
