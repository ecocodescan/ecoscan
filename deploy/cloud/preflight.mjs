// Read-only checks. Never log credentials, HTTP bodies, or provider error payloads.
import { execFileSync } from 'node:child_process';

const {
  API_ORIGIN, ECOSCAN_ORIGIN_TOKEN, RENDER_API_KEY, CLOUDFLARE_API_TOKEN,
  CLOUDFLARE_ACCOUNT_ID, PAGES_PROJECT, PUBLIC_ORIGIN
} = process.env;

if (!/^https:\/\/[a-z0-9-]+\.onrender\.com$/.test(API_ORIGIN ?? '') ||
    !/^[0-9a-f]{64}$/i.test(ECOSCAN_ORIGIN_TOKEN ?? '')) throw Error('Invalid origin settings');
if (!/^[0-9a-f]{32}$/i.test(CLOUDFLARE_ACCOUNT_ID ?? '') ||
    !/^[a-z0-9-]{1,58}$/.test(PAGES_PROJECT ?? '')) throw Error('Invalid Pages settings');

const ready = await fetch(API_ORIGIN + '/readyz', {
  headers: { 'x-ecoscan-origin': ECOSCAN_ORIGIN_TOKEN },
  redirect: 'error', signal: AbortSignal.timeout(90000)
});
if (!ready.ok || (await ready.json()).status !== 'ready') throw Error('Render readiness failed');
console.log('Protected Render readiness passed');
if (process.env.OPERATION === 'verify-oidc') {
  console.log('OIDC check only. Run verify to check the Render and Pages deployment keys.');
  process.exit(0);
}

if (RENDER_API_KEY) {
  execFileSync(process.execPath, ['deploy/cloud/render.mjs', 'preflight'], { stdio: 'inherit' });
  console.log('Render service settings verified');
}
if (CLOUDFLARE_API_TOKEN) {
  const project = await fetch(
    `https://api.cloudflare.com/client/v4/accounts/${CLOUDFLARE_ACCOUNT_ID}/pages/projects/${PAGES_PROJECT}`,
    { headers: { authorization: 'Bearer ' + CLOUDFLARE_API_TOKEN },
      redirect: 'error', signal: AbortSignal.timeout(30000) }
  );
  if (!project.ok) throw Error('Pages preflight returned ' + project.status);
  const { result } = await project.json();
  if (result.production_branch !== 'main' || !result.domains.includes(new URL(PUBLIC_ORIGIN).hostname)) {
    throw Error('Unexpected Pages branch or domain');
  }
  for (const key of ['ECOSCAN_ORIGIN_TOKEN', 'NEON_REALTIME_SECRET', 'NEON_DATABASE']) {
    if (result.deployment_configs.production.env_vars?.[key]?.type !== 'secret_text' ||
        result.deployment_configs.preview.env_vars?.[key]) throw Error('Check Pages binding ' + key);
  }
  console.log('Pages production destination and bindings verified');
}
if (!RENDER_API_KEY || !CLOUDFLARE_API_TOKEN) {
  throw Error('Both provider credentials are required in ecoscan-deployment/prod');
}
