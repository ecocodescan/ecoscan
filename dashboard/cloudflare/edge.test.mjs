import assert from 'node:assert/strict';
import { createEdge } from './edge.mjs';
import test from 'node:test';

// Use only the repository module and reserved example domains. No provider credentials.
const site = 'https://app.example.org';
const api = 'https://origin.example.org';
const edge = createEdge(site, api);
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

const checksUrl = site + '/api/v1/realtime/checks';
const checkHeaders = { authorization: 'Bearer access', 'x-ecoscan-session': 'current', origin: site };
const bindings = {
  ...env,
  NEON_DATABASE: 'test_db',
  NEON_REALTIME_SECRET: 'nrt_live_1' + Buffer.alloc(32).toString('base64url')
};

test('rejects unsigned requests, wrong methods and missing Neon bindings before checking identity', async t => {
  const network = t.mock.method(globalThis, 'fetch', () => { throw Error('Unexpected network'); });
  for (const [method, headers, config, status] of [
    ['GET', checkHeaders, bindings, 405],
    ['POST', {}, bindings, 401],
    ['POST', checkHeaders, env, 503],
    ['POST', { ...checkHeaders, origin: 'https://other.example.org' }, bindings, 403]
  ]) {
    const result = await edge.fetch(new Request(checksUrl, { method, headers }), config);
    assert.equal(result.status, status);
  }
  assert.equal(network.mock.callCount(), 0);
});

test('each seal checks the active admin session and only issues the fixed query', async t => {
  const profile = { sessionId: 'current', role: 'org_admin', authenticated: true };
  const network = t.mock.method(globalThis, 'fetch', async () => Response.json(profile));
  const request = () => edge.fetch(new Request(checksUrl, {
    method: 'POST', headers: checkHeaders, body: '{"query":"SELECT 1"}'
  }), bindings);
  const response = await request();
  assert.equal(response.status, 200);
  assert.equal(response.headers.get('cache-control'), 'private, no-store');
  const sealed = await response.json();
  assert.deepEqual(Object.keys(sealed).sort(), ['capability', 'expiresAt', 'queryFingerprint']);
  assert.ok(sealed.expiresAt > Date.now());
  const [url, init] = network.mock.calls[0].arguments;
  assert.equal(url.href, api + '/api/v1/auth/me');
  assert.equal(init.redirect, 'manual');
  assert.equal(init.headers.authorization, checkHeaders.authorization);
  profile.role = 'developer';
  assert.equal((await request()).status, 403);
  profile.role = 'platform_admin';
  profile.sessionId = 'different';
  assert.equal((await request()).status, 403);
  profile.sessionId = 'current';
  profile.authenticated = false;
  assert.equal((await request()).status, 403);
  assert.equal(network.mock.callCount(), 4);
});
