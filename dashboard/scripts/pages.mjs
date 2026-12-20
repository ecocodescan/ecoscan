import { readFile, writeFile } from 'node:fs/promises';
import { build } from 'esbuild';

const { API_ORIGIN, PUBLIC_ORIGIN, PAGES_PROJECT, GITHUB_SHA } = process.env;
if (!/^[a-z0-9][a-z0-9-]{0,56}[a-z0-9]$/.test(PAGES_PROJECT ?? '')) throw Error('Invalid Pages project');
if (!/^(?:[0-9a-f]{40}|[0-9a-f]{64})$/.test(GITHUB_SHA ?? '')) throw Error('Invalid commit');
if (!/^https:\/\/[a-z0-9-]+\.onrender\.com$/.test(API_ORIGIN ?? '')) throw Error('Use the Render HTTPS origin');
if (!/^https:\/\/([a-z0-9-]+\.)+[a-z]{2,}$/.test(PUBLIC_ORIGIN ?? '')) throw Error('Use a canonical public HTTPS origin');
const realtime = process.env.NEON_REALTIME_URL || '';
if (realtime && !/^wss:\/\/[a-z0-9.-]+\.neon\.tech\/?$/.test(realtime)) throw Error('Invalid Neon WebSocket URL');
const headers = await readFile('public/_headers', 'utf8');
await writeFile('dist/_headers', realtime
  ? headers.replace("connect-src 'self';", `connect-src 'self' ${new URL(realtime).origin};`)
  : headers);
await build({
  stdin: {
    contents: `import { createEdge } from './cloudflare/edge.mjs';
      export default createEdge(${JSON.stringify(PUBLIC_ORIGIN)}, ${JSON.stringify(API_ORIGIN)});`,
    resolveDir: process.cwd()
  },
  bundle: true, format: 'esm', platform: 'browser', target: 'es2022',
  // The sealer never opens sockets. Resolve the SDK's optional Node-only import for Pages.
  alias: { ws: 'data:text/javascript,export default globalThis.WebSocket' },
  outfile: 'dist/_worker.js'
});
await writeFile('dist/_routes.json', JSON.stringify({
  version: 1, include: ['/api/*', '/health', '/healthz', '/readyz'], exclude: []
}));
await writeFile('dist/version.json', JSON.stringify({ commit: GITHUB_SHA }));
await writeFile('dist/env-config.js', 'window.__ECOSCAN_ENV__ = ' + JSON.stringify({
  VITE_DATA_MODE: 'api', VITE_API_BASE_URL: '/', VITE_ENFORCE_HTTPS: 'true',
  VITE_ENABLE_MOCK_FALLBACK: 'false', VITE_API_TIMEOUT_MS: '90000',
  VITE_NEON_REALTIME_URL: realtime
}) + ';\n');
