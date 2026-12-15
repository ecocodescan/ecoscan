import { setTimeout as sleep } from 'node:timers/promises';
const { PUBLIC_ORIGIN, GITHUB_SHA } = process.env;
async function read(path) {
  const response = await fetch(PUBLIC_ORIGIN + path, {
    redirect: 'error', signal: AbortSignal.timeout(90000), cache: 'no-store'
  });
  if (!response.ok) throw Error(path + ' returned ' + response.status);
  return response.json();
}
for (let attempt = 0; attempt < 12; attempt++) {
  try {
    if ((await read('/version.json')).commit === GITHUB_SHA &&
        (await read('/readyz')).status === 'ready' &&
        (await read('/api/v1/openapi.json')).paths?.['/api/v1/scans']) {
      console.log('Pages version, edge routing and API readiness confirmed');
      process.exit(0);
    }
  } catch {
    console.log('Waiting for Pages propagation, attempt', attempt + 1);
  }
  await sleep(10000);
}
throw Error('Review the Pages deployment, bindings and DNS before proceeding');
