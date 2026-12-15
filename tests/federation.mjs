// Exercise the optional access-token adapter against an ephemeral local issuer.
// Only the test public key enters the disposable API container.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { generateKeyPairSync, randomUUID, sign } from 'node:crypto';
import { mkdtempSync, readFileSync, writeFileSync, unlinkSync, rmdirSync } from 'node:fs';
import { request } from 'node:https';
import { join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

const { privateKey, publicKey } = generateKeyPairSync('rsa', { modulusLength: 2048 });
const issuer = 'https://test-issuer.invalid';
const sub = randomUUID();
const email = sub + '@example.org';
const name = 'ecoscan-test-' + sub;
const tmp = mkdtempSync(join(process.cwd(), 'ecoscan-issuer-'));
const jwk = join(tmp, 'signing.jwk');
const ca = readFileSync('.ecoscan-certs/ca/ecoscan-root-ca.crt');
const podman = (...args) => execFileSync('podman', args, { encoding: 'utf8' });
const db = sql => execFileSync('podman', ['exec','-i','ecoscan-db','sh','-ec',
  'psql -X -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"'], {input:sql});
const b64 = value => Buffer.from(JSON.stringify(value)).toString('base64url');
function token(fields = {}) {
  const claims = { iss: issuer, sub, scope:'ecoscan:api', aud:'test-fleet', exp:Math.floor(Date.now()/1000)+60, ...fields };
  const encoded = b64({alg:'RS256',typ:'at+jwt'}) + '.' + b64(claims);
  return encoded + '.' + sign('sha256', Buffer.from(encoded), privateKey).toString('base64url');
}
function status(port, path, auth, body) {
  return new Promise((resolve, reject) => {
    const headers = {'Content-Type':'application/json'};
    if (auth) headers.Authorization='Bearer '+auth;
    const req = request({hostname:'127.0.0.1',port,path,ca,method:body?'POST':'GET',
      minVersion:'TLSv1.3',ecdhCurve:'X25519MLKEM768',headers, agent:false,timeout:5000}, res=>{
        res.resume();
        res.on('end',()=>resolve(res.statusCode));
      });
    req.on('timeout',()=>req.destroy(new Error('Test API timeout')));
    req.on('error',reject);
    req.end(body && JSON.stringify(body));
  });
}
let started = false;
try {
  writeFileSync(jwk,JSON.stringify(publicKey.export({format:'jwk'})),{mode:0o644});
  podman('compose','-f','compose.yaml','run','--no-deps','--rm','-d','--name',name,
    '-p','127.0.0.1::8443','-e','OIDC_ISSUER='+issuer,'-e','OIDC_AUDIENCE=test-fleet',
    '-v',jwk+':/tmp/signing.jwk:ro','-e','OIDC_PUBLIC_KEY_FILE=/tmp/signing.jwk','ecoscan-api');
  started = true;
  const port = Number(podman('port',name,'8443/tcp').trim().split(':').at(-1));
  assert.ok(port>0);
  for(let n=0;n<40;n++){
    if(await status(port,'/readyz').catch(()=>0)===200) break;
    await delay(300);
  }
  assert.equal(await status(port,'/api/v1/auth/register',null,{
    email, password:randomUUID()+'Ax9!',fullName:'Federated Reader',role:'Developer',
    organization:process.env.ECOSCAN_ORG || 'acme'
  }),201);
  const read = claims => status(port,'/api/v1/overview',token(claims));
  assert.equal(await read(),401);
  db("INSERT INTO federated_subjects(issuer,subject,user_id) SELECT '"+issuer+"','"+sub+"',id FROM users WHERE email_lower='"+email+"';");
  assert.equal(await read(),200);
  for(const claims of [{aud:'other'},{iss:'https://other.invalid'},{scope:'unrelated'},{exp:1}]) {
    assert.equal(await read(claims),401);
  }
  db("DELETE FROM federated_subjects WHERE issuer='"+issuer+"' AND subject='"+sub+"';");
  assert.equal(await read(),401);
  console.log('PASS pre-linked external subject, issuer, audience, scope, expiry and unlink');
} finally {
  if(started) podman('stop','--time','15',name);
  unlinkSync(jwk);
  rmdirSync(tmp);
}
