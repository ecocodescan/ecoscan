import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';

// Use only the repository module and reserved example domains. No provider credentials.
const site = 'https://app.example.org';
const api = 'https://origin.example.org';
const source = (await readFile(new URL('./edge.mjs', import.meta.url), 'utf8'))
  .replace('__PUBLIC_ORIGIN__', site)
  .replace('__API_ORIGIN__', api);
const { default: edge } = await import('data:text/javascript;base64,' + Buffer.from(source).toString('base64'));
const env = { ECOSCAN_ORIGIN_TOKEN: 'a'.repeat(64) };

test('rejects missing bindings, untrusted sites and non-API paths before forwarding', async t => {
  const network = t.mock.method(globalThis, 'fetch', () => { throw Error('Unexpected outbound request'); });
  for (const [url, headers, bindings, status] of [
    [site + '/readyz', {}, {}, 503],
    [site + '/metrics', {}, env, 404],
    [site + '/api/v1/auth/login', { origin: 'https://other.example.org' }, env, 403],
    ['https://preview.example.org/readyz', {}, env, 403]
  ]) {
    assert.equal((await edge.fetch(new Request(url, { headers }), bindings)).status, status);
  }
  assert.equal(network.mock.callCount(), 0);
});

test('preserves request and response semantics, strips proxy credentials and disables caching', async t => {
  const network = t.mock.method(globalThis, 'fetch', async () =>
    new Response('{"ok":true}', {
      status: 201,
      headers: { 'x-ecoscan-origin': 'unexpected', 'set-cookie': 'ecoscan_refresh=new; HttpOnly; Secure' }
    }));
  const result = await edge.fetch(new Request(site + '/api/v1/auth/refresh?test=true', {
    method: 'POST', body: '{}',
    headers: {
      cookie: 'private=other; ecoscan_refresh=old', origin: site, 'x-ecoscan-origin': 'injected',
      'x-forwarded-for': '192.0.2.1', authorization: 'Bearer access', 'content-type': 'application/json'
    }
  }), env);
  const [url, init] = network.mock.calls[0].arguments;
  assert.equal(url.href, api + '/api/v1/auth/refresh?test=true');
  assert.equal(init.method, 'POST');
  assert.equal(await new Response(init.body).text(), '{}');
  assert.equal(init.redirect, 'manual');
  assert.equal(init.headers.get('authorization'), 'Bearer access');
  assert.equal(init.headers.get('cookie'), 'ecoscan_refresh=old');
  assert.equal(init.headers.get('x-ecoscan-origin'), env.ECOSCAN_ORIGIN_TOKEN);
  assert.equal(init.headers.has('x-forwarded-for'), false);
  assert.equal(result.status, 201);
  assert.equal(result.headers.get('cache-control'), 'private, no-store');
  assert.equal(result.headers.has('x-ecoscan-origin'), false);
  assert.match(result.headers.get('set-cookie'), /HttpOnly/);
});

test('never follows redirects or leaks refresh cookies on scanner calls', async t => {
  const network = t.mock.method(globalThis, 'fetch', async () => Response.redirect('https://other.example.org'));
  const result = await edge.fetch(new Request(site + '/api/v1/scans', {
    headers: { cookie: 'ecoscan_refresh=private', 'x-ecoscan-api-key': 'test', 'idempotency-key': 'one' }
  }), env);
  assert.equal(result.status, 502);
  const headers = network.mock.calls[0].arguments[1].headers;
  assert.equal(headers.has('cookie'), false);
  assert.equal(headers.get('x-ecoscan-api-key'), 'test');
  assert.equal(headers.get('idempotency-key'), 'one');
});
