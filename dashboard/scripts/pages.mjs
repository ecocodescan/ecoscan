import { readFile, writeFile } from 'node:fs/promises';

const { API_ORIGIN, PUBLIC_ORIGIN, PAGES_PROJECT, GITHUB_SHA } = process.env;
if (!/^[a-z0-9][a-z0-9-]{0,56}[a-z0-9]$/.test(PAGES_PROJECT ?? '')) throw Error('Invalid Pages project');
if (!/^(?:[0-9a-f]{40}|[0-9a-f]{64})$/.test(GITHUB_SHA ?? '')) throw Error('Invalid commit');
if (!/^https:\/\/[a-z0-9-]+\.onrender\.com$/.test(API_ORIGIN ?? '')) throw Error('Use the Render HTTPS origin');
if (!/^https:\/\/([a-z0-9-]+\.)+[a-z]{2,}$/.test(PUBLIC_ORIGIN ?? '')) throw Error('Use a canonical public HTTPS origin');
const edge = await readFile('cloudflare/edge.mjs', 'utf8');
await writeFile('dist/_worker.js', edge.replace('__API_ORIGIN__', API_ORIGIN).replace('__PUBLIC_ORIGIN__', PUBLIC_ORIGIN));
await writeFile('dist/_routes.json', JSON.stringify({
  version: 1, include: ['/api/*', '/health', '/healthz', '/readyz'], exclude: []
}));
await writeFile('dist/version.json', JSON.stringify({ commit: GITHUB_SHA }));
await writeFile('dist/env-config.js', 'window.__ECOSCAN_ENV__ = ' + JSON.stringify({
  VITE_DATA_MODE: 'api', VITE_API_BASE_URL: '/', VITE_ENFORCE_HTTPS: 'true',
  VITE_ENABLE_MOCK_FALLBACK: 'false', VITE_API_TIMEOUT_MS: '90000'
}) + ';\n');
