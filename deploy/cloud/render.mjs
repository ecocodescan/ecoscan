import { setTimeout as sleep } from 'node:timers/promises';

const { RENDER_API_KEY, RENDER_SERVICE_ID, API_ORIGIN, GITHUB_SHA, ECOSCAN_ORIGIN_TOKEN } = process.env;
if (!RENDER_API_KEY || !/^srv-[a-z0-9]+$/.test(RENDER_SERVICE_ID ?? '') ||
    !/^[0-9a-f]{64}$/i.test(ECOSCAN_ORIGIN_TOKEN ?? '') ||
    !/^https:\/\/[a-z0-9-]+\.onrender\.com$/.test(API_ORIGIN ?? '')) {
  throw Error('Check Render deployment settings');
}
const service = 'https://api.render.com/v1/services/' + RENDER_SERVICE_ID;
async function render(path, body) {
  const response = await fetch(service + path, {
    method: body ? 'POST' : 'GET', redirect: 'error', signal: AbortSignal.timeout(30000),
    headers: { authorization: 'Bearer ' + RENDER_API_KEY, 'content-type': 'application/json' },
    body: body && JSON.stringify(body)
  });
  if (!response.ok) throw Error('Render API returned ' + response.status);
  return response.json();
}
const target = await render('');
if (target.serviceDetails?.url !== API_ORIGIN || target.branch !== 'main' || target.autoDeploy === 'yes' ||
    (target.autoDeployTrigger && target.autoDeployTrigger !== 'off')) {
  throw Error('Review the Render service URL, main branch and auto-deploy settings');
}
if (process.argv[2] === 'preflight') process.exit(0);
if (process.argv[2] !== 'deploy' || !/^(?:[0-9a-f]{40}|[0-9a-f]{64})$/.test(GITHUB_SHA ?? '')) throw Error('Invalid deploy');
const deploy = await render('/deploys', { commitId: GITHUB_SHA });
if (!/^dep-[a-z0-9]+$/.test(deploy.id)) throw Error('Missing Render deployment ID');
console.log('Waiting for Render deployment', deploy.id);
const deadline = Date.now() + 35 * 60_000;
while (true) {
  if (Date.now() > deadline) throw Error('Deployment timed out. Check Render before retrying.');
  await sleep(15000);
  const current = await render('/deploys/' + deploy.id);
  if (current.status === 'live') {
    if (current.commit?.id !== GITHUB_SHA) throw Error('Unexpected live commit');
    break;
  }
  if (/failed|canceled|cancelled|deactivated|suspended/.test(current.status)) {
    throw Error('Render deployment ' + current.status);
  }
}
const ready = await fetch(API_ORIGIN + '/readyz', {
  headers: { 'x-ecoscan-origin': ECOSCAN_ORIGIN_TOKEN },
  redirect: 'error', signal: AbortSignal.timeout(90000)
});
if (!ready.ok || (await ready.json()).status !== 'ready') throw Error('API readiness failed');
const direct = await fetch(API_ORIGIN + '/api/v1/openapi.json', { redirect: 'error', signal: AbortSignal.timeout(20000) });
if (direct.status !== 404) throw Error('Render origin is not protected');
