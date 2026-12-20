// Read-only check for the managed EcoScan pilot. No credentials or local env files.
import { connect as tcp } from 'node:net';
import { connect as tls } from 'node:tls';
import { once } from 'node:events';

const site = 'ecoscan-dashboard.pages.dev';
const api = 'ecoscan-api-pilot.onrender.com';
const { NEON_HOST: database, EXPECTED_SHA: revision } = process.env;
if (database && !/^ep-[a-z0-9-]+(?:\.[a-z0-9-]+)+\.neon\.tech$/.test(database)) {
  throw Error('NEON_HOST must be a Neon hostname only. Do not supply a URL or credentials.');
}
if (revision && !/^(?:[a-f0-9]{40}|[a-f0-9]{64})$/.test(revision)) throw Error('Invalid EXPECTED_SHA');
if (process.env.NODE_TLS_REJECT_UNAUTHORIZED === '0') throw Error('Enable certificate validation');

function requireCheck(ok, message) {
  if (!ok) throw Error(message);
}

async function certificate(host, postgres = false) {
  const label = postgres ? 'Neon' : host;
  let raw, socket;
  const signal = AbortSignal.timeout(20000);
  try {
    if (postgres) {
      // Standard PostgreSQL SSLRequest. Stop before the startup message or authentication.
      raw = tcp({ host, port: 5432, signal });
      const response = once(raw, 'data', { signal });
      raw.write(Buffer.from('0000000804d2162f', 'hex'));
      const [answer] = await response;
      requireCheck(answer.toString() === 'S', 'PostgreSQL did not accept TLS');
    }
    socket = tls({
      ...(raw ? { socket: raw } : { host, port: 443 }),
      servername: host, rejectUnauthorized: true, minVersion: 'TLSv1.2', signal
    });
    await once(socket, 'secureConnect', { signal });
    requireCheck(socket.authorized, 'Certificate validation failed');
    const leaf = socket.getPeerCertificate();
    const until = new Date(leaf.valid_to);
    const days = Math.floor((until.getTime() - Date.now()) / 86400000);
    console.log(label, socket.getProtocol(), socket.getCipher().name,
      'issuer', leaf.issuer.CN, 'expires', until.toISOString(), 'days left', days);
    if (days < 14) console.warn(label, 'Check provider certificate renewal');
  } catch (error) {
    // Avoid printing a database hostname or a provider response on failure.
    throw Error(label + ' TLS check failed (' + (error.code ?? error.name) + ')');
  } finally {
    socket?.destroy();
    raw?.destroy();
  }
}

async function request(url) {
  return fetch(url, { redirect: 'manual', signal: AbortSignal.timeout(90000), cache: 'no-store' });
}

for (const host of [site, api, 'app.infisical.com', 'api.github.com',
  'token.actions.githubusercontent.com', 'api.render.com', 'api.cloudflare.com']) {
  await certificate(host);
}
if (database) await certificate(database, true);
else console.log('Skipped the direct PostgreSQL handshake. Set NEON_HOST to include it.');

for (const host of [site, api]) {
  // Only the bare, unauthenticated root is requested over HTTP.
  const response = await request('http://' + host + '/');
  await response.body?.cancel();
  requireCheck([301, 302, 307, 308].includes(response.status) &&
    response.headers.get('location') === 'https://' + host + '/', 'Check HTTPS redirect for ' + host);
}
const root = 'https://' + site;
for (const path of ['/login', '/readyz']) {
  const response = await request(root + path);
  const age = response.headers.get('strict-transport-security')?.match(/max-age=(\d+)/i);
  requireCheck(response.ok && Number(age?.[1]) > 0, 'Check status and HSTS on ' + path);
  if (path === '/readyz') {
    const health = await response.json();
    requireCheck(health.status === 'ready' && health.dbSslMode === 'verify-full',
      'Check API readiness and database TLS policy');
    console.log('Render TLS mode', health.tlsMode, 'database mode', health.dbSslMode);
  } else await response.body?.cancel();
}
const version = await request(root + '/version.json');
requireCheck(version.ok, 'Version unavailable');
const { commit } = await version.json();
requireCheck(/^(?:[a-f0-9]{40}|[a-f0-9]{64})$/.test(commit) && (!revision || commit === revision),
  'Unexpected release revision');
console.log('HTTPS redirects, HSTS and readiness passed for', commit);
