// Local, disposable Podman profile only. All requests verify the test CA and hybrid TLS.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { request, Agent } from 'node:https';
import { randomUUID, createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { setTimeout as delay } from 'node:timers/promises';

const env = process.env;
const org = env.ECOSCAN_ORG || 'acme';
const api = Number(env.API_HTTPS_PORT || 8444);
const ca = readFileSync(env.ECOSCAN_CA_CERT || '.ecoscan-certs/ca/ecoscan-root-ca.crt');
const agent = new Agent({ ca, keepAlive: true, minVersion: 'TLSv1.3', ecdhCurve: 'X25519MLKEM768' });
const key = { 'X-EcoScan-Api-Key': env.ECOSCAN_INGEST_API_KEY };
assert.ok(key['X-EcoScan-Api-Key'], 'Use node --env-file=.env tests/stack.mjs in the local installation');
const run = randomUUID().slice(0, 12);
const user = {email: 'qa-' + run + '@example.org', password: randomUUID() + 'Ab3!', fullName: 'Contract Tester', role: 'Developer', organization: org};
const scan = {
  organization: org, team: 'QA ' + run, repository: 'qa/' + run, language: 'Rust',
  gitBranch: 'main', filesScanned: 7, linesScanned: 250, durationMs: 120,
  ecoScore: 96, findings: [], methodologyVersion: 'ecoscan-1',
  carbonModel: {profile:'test', pue:1.15, annualRequests:5000000, energyKwh:20, operationalKwh:20,
    operationalKg:4, embodiedKg:1, gridGPerKwh:200, avoidableKwh:2}
};

function call(path, status, headers = {}, body, port = api, method = body ? 'POST' : 'GET') {
  return new Promise((resolve, reject) => {
    const req = request({ hostname:'127.0.0.1', port, path:'/api/v1/' + path, agent,
      headers:{'Content-Type':'application/json', ...headers}, method,
      timeout: 20000 }, res => {
      let text = '';
      res.setEncoding('utf8');
      res.on('data', part => { text += part; });
      res.on('end', () => {
        if (res.statusCode !== status) {
          const error = new Error(path + ' expected ' + status + ', received ' + res.statusCode +
            (res.statusCode >= 400 ? ' ' + text.slice(0, 250) : ''));
          error.status = res.statusCode;
          error.retryAfter = Number(res.headers['retry-after'] || 1);
          reject(error);
          return;
        }
        try {
          resolve({data: text ? JSON.parse(text) : null, cookie: res.headers['set-cookie']?.[0]});
        } catch (error) { reject(error); }
      });
    });
    req.on('timeout', () => req.destroy(new Error('Local test timed out')));
    req.on('error', reject);
    req.end(body && JSON.stringify(body));
  });
}

async function provisionTenant(role='org_admin') {
  assert.ok(['org_admin','viewer','sustainability_manager','security_auditor'].includes(role));
  // This is a disposable test organization. Only locally generated IDs enter the SQL.
  const code = randomUUID() + randomUUID();
  const digest = createHash('sha256').update(code).digest('hex');
  const tenant = 'qa-' + run;
  const email = role + '-' + run + '@example.org';
  const inv = {...user, invitationCode:code, organization:tenant, email};
  execFileSync('podman', ['exec','-i','ecoscan-db','psql','-X','-v','ON_ERROR_STOP=1',
    '-U',env.POSTGRES_USER || 'ecoscan','-d',env.POSTGRES_DB || 'ecoscan'], {
    input: "INSERT INTO registration_invites VALUES ('" + digest + "','" + tenant + "','" + email +
      "','"+role+"',now()+interval '1 hour');\n"
  });
  return {tenant,email,inv};
}

async function invitations() {
  const {tenant,email,inv}=await provisionTenant();
  await call('auth/register',403,{}, {...inv,email:'other-'+email});
  const owner=(await call('auth/register',201,{},inv)).data;
  assert.equal(owner.role,'org_admin');
  const auth={Authorization:'Bearer '+owner.accessToken};
  const member = {id:'m-1', name:'Morgan Lee', email, role:'Developer'};
  const team = {name:'Contracts',lead:'Sam',languages:['Rust'],confluenceUrl:'',members:[member],repos:[]};
  await call('teams',422,auth,{...team,members:[{...member,role:'Piu3A*'}]});
  await call('teams',422,auth,{...team,members:[member,{...member,id:member.id+' '}]});
  const created = (await call('teams',201,auth,team)).data;
  assert.deepEqual(created.members,[member]);
  const updated = (await call('teams/'+created.id,200,auth,{...team,lead:'Casey'},api,'PUT')).data;
  assert.equal(updated.lead,'Casey');
  await call('audit-events',200,auth);
  const scoped=(await call('auth/api-keys',201,auth,{name:'Test publisher',expiresInDays:1,team:scan.team,repository:scan.repository})).data;
  const publisher={'X-EcoScan-Api-Key':scoped.apiKey};
  await call('scans',403,publisher,scan);
  await call('scans',201,publisher,{...scan,organization:tenant});
  await call('overview',403,publisher);
  const permitted={...scan,organization:tenant};
  await call('scans',403,publisher,{...permitted,team:'Other'});
  await call('scans/batch',403,publisher,{scans:[permitted,{...permitted,repository:'restricted'}]});
  await call('scan-jobs',403,publisher,{...permitted,repository:'restricted'});
  const keyPath='auth/api-keys/'+scoped.id;
  const rotated=(await call(keyPath+'/rotate',200,auth,{})).data;
  await call('scans',401,publisher,permitted);
  const replacement={'X-EcoScan-Api-Key':rotated.apiKey};
  await call('scans',201,replacement,permitted);
  await call(keyPath,200,auth,undefined,api,'DELETE');
  await call('scans',401,replacement,permitted);
  const limit={annualKg:10,annualKwh:45};
  await call('targets',200,auth,limit,api,'PUT');
  assert.equal((await call('targets/progress',200,auth)).data.remainingKg,5);
  const stricter={repository:scan.repository,minScore:99,maxSci:1.5,maxEdr:5};
  await call('policies',200,auth,stricter,api,'PUT');
  assert.equal((await call('scans',201,auth,permitted)).data.gate,'FAILED');
  await call('targets',403,{Authorization:'Bearer '+(await call('auth/register',201,{}, {...user,email:'different-'+email})).data.accessToken},limit,api,'PUT');
  await call('auth/register',403,{}, {...inv,email:'another-'+email});
  const restricted=(await call('auth/register',201,{}, {...user,email:'dev-'+email,role:'org_admin'})).data;
  assert.equal(restricted.role,'developer');
  await call('audit-events',403,{Authorization:'Bearer '+restricted.accessToken});
  await call('auth/api-keys',403,{Authorization:'Bearer '+restricted.accessToken},{name:'No privilege'});
  for (const role of ['viewer','security_auditor','sustainability_manager']) {
    const invite=await provisionTenant(role);
    const session=(await call('auth/register',201,{},invite.inv)).data;
    assert.equal(session.role,role);
    const access={Authorization:'Bearer '+session.accessToken};
    await call('repositories/coverage',200,access);
    await call('auth/api-keys',403,access);
    await call('audit-events',role==='security_auditor'?200:403,access);
    await call('targets',role==='sustainability_manager'?200:403,access,limit,api,'PUT');
    if (role!=='sustainability_manager'){
      await call('scans',403,access,permitted);
      await call('scan-jobs',403,access,permitted);
    }
  }
  console.log('PASS invitation binding, scoped key, cross-tenant denial and role assignment');
}

async function contracts() {
  await call('overview',401,{'X-Goog-Authenticated-User-Email':'accounts.google.com:test@example.org'});
  await call('overview',403,key);
  await call('scans',403,key,{...scan,organization:'another-org'});
  await call('scans/batch',403,key,{scans:[scan,{...scan,organization:'another-org'}]});
  await call('scans',422,key,{...scan,carbonModel:{...scan.carbonModel,annualRequests:0}});
  await call('auth/register',403,{Origin:'https://other.invalid'},user);
  await call('auth/refresh',401,{},{});
  await call('auth/login',401,{}, {email:user.email,password:'Unknown12!'});
  await call('scans/batch',422,key,{scans:[]});
  const duplicate={...scan,scanId:randomUUID()};
  await call('scans/batch',422,key,{scans:[duplicate,duplicate]});
  for (const change of [{operationalKg:8},{avoidableKwh:21},{pue:0.8},{gridGPerKwh:-1}]) {
    await call('scans',422,key,{...scan,carbonModel:{...scan.carbonModel,...change}});
  }
  await call('scans',422,key,{...scan,methodologyVersion:'unknown'});
  const session = await call('auth/register',201,{},user);
  assert.ok(session.data.accessToken && !session.data.refreshToken);
  assert.match(session.cookie,/HttpOnly/i);
  assert.match(session.cookie,/Secure/i);
  const login = await call('auth/login',200,{}, {email:user.email,password:user.password});
  const auth = { Authorization:'Bearer ' + login.data.accessToken };
  await call('auth/me',200,auth,undefined,Number(env.FRONTEND_HTTPS_PORT || 8443));
  await call('teams?cursor=bad',422,auth);
  await call('scans/'+randomUUID(),404,auth);
  for (const query of ['limit=0','limit=1001','team_id=0','cursor=invalid']) {
    await call('scans?'+query,422,auth);
  }
  const sessionPath = 'auth/sessions/' + session.data.sessionId;
  await call(sessionPath,200,auth,undefined,api,'DELETE');
  await call(sessionPath,404,auth,undefined,api,'DELETE');
  await call('auth/me',401,{Authorization:'Bearer '+session.data.accessToken});
  if (process.argv.includes('--provision')) await invitations();
  const id = {'Idempotency-Key':randomUUID(),...key};
  const writes = await Promise.all(Array.from({length:6}, () => call('scans',201,id,scan)));
  assert.equal(new Set(writes.map(r => r.data.scanUuid)).size,1);
  assert.equal(writes[0].data.grade,'A+');
  assert.equal(writes[0].data.sciGPer1kReq,1);
  await call('scans',409,id,{...scan,linesScanned:300});
  const batch = {scans:[1,2].map(i => ({...scan,repository:scan.repository + '-' + i,scanId:randomUUID()}))};
  const a = await call('scans/batch',201,key,batch);
  const b = await call('scans/batch',201,key,batch);
  assert.deepEqual(a.data,b.data);
  const page = (await call('repositories?limit=1',200,auth)).data;
  assert.ok(page.nextCursor);
  const next = (await call('repositories?limit=1&cursor=' + page.nextCursor,200,auth)).data;
  assert.notEqual(page.items[0].name,next.items[0].name);
  let summary;
  for (let i=0;i<50;i++) {
    summary=(await call('teams?search='+run,200,auth)).data.items[0];
    if (summary?.reposCount === 3) break;
    await delay(200);
  }
  assert.equal(summary?.reposCount,3);
  assert.equal(summary.sciGPer1kReq,1);
  const detail = (await call('teams/' + summary.id,200,auth)).data;
  assert.equal(detail.team.trends.score.year.length,1);
  assert.equal(detail.repositories.length,3);
  const record=(await call('repositories/lookup?repo='+encodeURIComponent(scan.repository),200,auth)).data;
  assert.equal(record.trends.dates.length,1);
  const receipt = (await call('scans/' + writes[0].data.scanUuid,200,auth)).data;
  assert.equal(receipt.repository,scan.repository);
  const push = 'integrations/gcp/pubsub';
  const envelope = {subscription:'projects/qa/subscriptions/qa',
    message:{messageId:randomUUID(),data:Buffer.from(JSON.stringify(scan)).toString('base64')}};
  const ack = (await call(push,200,key,envelope)).data;
  assert.equal(ack.acked,true);
  assert.deepEqual((await call(push,200,key,envelope)).data,ack);
  await call(push,400,key,{...envelope,message:{...envelope.message,data:'not base64!'}});
  await call(push,422,key,{...envelope,message:{...envelope.message,data:'e30='}});
  const refreshed=await call('auth/refresh',200,{cookie:login.cookie.split(';')[0]},{});
  await call('auth/refresh',401,{cookie:login.cookie.split(';')[0]},{});
  assert.ok(refreshed.cookie && refreshed.cookie !== login.cookie);
  await call('auth/logout',200,{cookie:refreshed.cookie.split(';')[0],Authorization:'Bearer '+refreshed.data.accessToken},{});
  await call('auth/me',401,{Authorization:'Bearer '+refreshed.data.accessToken});
  console.log('PASS TLS, identity, CORS, tenant, SCI, concurrent replay, batch, paging, rollups and sessions');
}

async function load() {
  const count = Number(env.SCANS || 120);
  const parallel = Number(env.WORKERS || 8);
  const repos = Number(env.REPOS || 10000);
  const teams = Number(env.TEAMS || 1000);
  const findings = Number(env.FINDINGS || 10);
  for (const [v,max] of [[count,1000000],[parallel,100],[repos,100000],[teams,10000],[findings,10000]]) {
    assert.ok(Number.isInteger(v) && v>0 && v<=max);
  }
  const readEvery = Number(env.READ_EVERY || 0);
  assert.ok(Number.isInteger(readEvery) && readEvery >= 0);
  const isolated=process.argv.includes('--provision') ? await provisionTenant() : null;
  const reader = readEvery || isolated ? (await call('auth/register',201,{},isolated?.inv ?? user)).data : null;
  const auth = reader && {Authorization:'Bearer '+reader.accessToken};
  const credential = isolated && (await call('auth/api-keys',201,auth,{name:'load',expiresInDays:1})).data;
  const writer = isolated ? {'X-EcoScan-Api-Key':credential.apiKey} : key;
  const organization = isolated?.tenant ?? org;
  let throttled=0;
  async function boundedCall(...args) {
    for (let attempt=1;;attempt++) {
      try { return await call(...args); }
      catch (err) {
        if (err.status!==429 || attempt>=4) throw err;
        throttled++;
        await delay(err.retryAfter*1000+Math.random()*150);
      }
    }
  }
  const reads = [];
  const samples = [];
  let index=0;
  const start = performance.now();
  const issues=Array.from({length:findings},(_,i)=>({
    ruleId:'ES-PY-01',ruleName:'Avoid range list',severity:'LOW',filePath:'src/main.py',
    line:i+1,column:1,suggestedFix:'Use range directly'
  }));
  await Promise.all(Array.from({length:parallel},async()=>{
    while (index<count) {
      const i=index++;
      const repo=i%repos;
      const t=performance.now();
      await boundedCall('scans',201,{'Idempotency-Key':run+'-'+i,...writer},
        {...scan,organization,team:'Load '+(repo%teams),repository:'load/repo-'+repo,language:'Python',findings:issues});
      samples.push(performance.now()-t);
      if (readEvery && i % readEvery === 0) {
        const readStart=performance.now();
        await boundedCall(i % (readEvery*2) ? 'overview' : 'repositories/health?limit=100',200,auth);
        reads.push(performance.now()-readStart);
      }
    }
  }));
  samples.sort((a,b)=>a-b);
  reads.sort((a,b)=>a-b);
  if (reads.length) console.log(JSON.stringify({reads:reads.length,readP95ms:Math.ceil(reads[Math.ceil(.95*reads.length)-1])}));
  const pct=p=>Math.ceil(samples[Math.ceil(p*count)-1]);
  console.log(JSON.stringify({count,parallel,findings,throttled,scansPerSecond:+(count*1000/(performance.now()-start)).toFixed(2),
    p50ms:pct(.5),p95ms:pct(.95),p99ms:pct(.99)}));
  if (isolated) {
    await call('auth/api-keys/'+credential.id,200,auth,undefined,api,'DELETE');
    const startDrain=performance.now();
    const expected=Math.min(repos,count);
    let totals;
    for (let retry=0;retry<120;retry++) {
      totals=(await call('overview',200,auth)).data;
      if (totals.reposCount===expected && totals.teamsCount===Math.min(teams,expected)) break;
      await delay(500);
    }
    assert.equal(totals.reposCount,expected);
    assert.equal(totals.teamsCount,Math.min(teams,expected));
    assert.equal((await call('repositories/coverage',200,auth)).data.scanned,expected);
    console.log(JSON.stringify({organization,teams:totals.teamsCount,repos:totals.reposCount,additionalWaitForTotalsMs:Math.ceil(performance.now()-startDrain)}));
  }
  if (env.P95_MS) assert.ok(pct(.95)<=Number(env.P95_MS));
}

try {
  if (env.REPLAY_METADATA) {
    const saved = JSON.parse(readFileSync(env.REPLAY_METADATA, 'utf8'));
    assert.ok(saved.scanId);
    const first = (await call('scans',201,key,saved)).data;
    const replay = (await call('scans',201,{...key,'Idempotency-Key':saved.scanId},saved)).data;
    assert.equal(first.scanUuid,replay.scanUuid);
    console.log('PASS native metadata replay');
  } else if (process.argv.includes('--load')) await load();
  else await contracts();
} finally { agent.destroy(); }
