import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

export const DEFAULT_PQC_ECDH_CURVES = 'X25519MLKEM768:MLKEM768:X25519:prime256v1';

export const DEFAULT_DNS_SANS = [
  'localhost',
  '*.localhost',
  'ecoscan-frontend',
  'ecoscan-e2e-frontend',
  'ecoscan-api'
];

export const DEFAULT_IP_SANS = ['127.0.0.1', '::1'];

const OID_COMMON_NAME = '2.5.4.3';
const OID_ORG_NAME = '2.5.4.10';
const OID_ORG_UNIT = '2.5.4.11';
const OID_ECDSA_WITH_SHA384 = '1.2.840.10045.4.3.3';
const OID_ML_DSA_65 = '2.16.840.1.101.3.4.3.18';
const OID_EXT_SUBJECT_KEY_ID = '2.5.29.14';
const OID_EXT_KEY_USAGE = '2.5.29.15';
const OID_EXT_SAN = '2.5.29.17';
const OID_EXT_BASIC_CONSTRAINTS = '2.5.29.19';
const OID_EXT_AUTH_KEY_ID = '2.5.29.35';
const OID_EXT_EXTENDED_KEY_USAGE = '2.5.29.37';
const OID_EKU_SERVER_AUTH = '1.3.6.1.5.5.7.3.1';

function derLength(length) {
  if (length < 128) return Buffer.from([length]);
  const bytes = [];
  let value = length;
  while (value > 0) {
    bytes.unshift(value & 0xff);
    value >>= 8;
  }
  return Buffer.from([0x80 | bytes.length, ...bytes]);
}

function derTlv(tag, body) {
  return Buffer.concat([Buffer.from([tag]), derLength(body.length), body]);
}

function derSeq(...items) {
  return derTlv(0x30, Buffer.concat(items));
}

function derSet(...items) {
  return derTlv(0x31, Buffer.concat(items));
}

function derOid(oid) {
  const parts = oid.split('.').map(Number);
  const encoded = [parts[0] * 40 + parts[1]];
  for (const part of parts.slice(2)) {
    const stack = [part & 0x7f];
    let v = part >> 7;
    while (v > 0) {
      stack.unshift((v & 0x7f) | 0x80);
      v >>= 7;
    }
    encoded.push(...stack);
  }
  return derTlv(0x06, Buffer.from(encoded));
}

function derInteger(input) {
  const buf = Buffer.isBuffer(input) ? input : Buffer.from([input]);
  const needsZeroPad = (buf[0] & 0x80) !== 0;
  return derTlv(0x02, needsZeroPad ? Buffer.concat([Buffer.from([0x00]), buf]) : buf);
}

function derBitString(buf, unusedBits = 0) {
  return derTlv(0x03, Buffer.concat([Buffer.from([unusedBits]), buf]));
}

function derOctetString(buf) {
  return derTlv(0x04, buf);
}

function derBoolean(value) {
  return derTlv(0x01, Buffer.from([value ? 0xff : 0x00]));
}

function derUtf8String(text) {
  return derTlv(0x0c, Buffer.from(text, 'utf8'));
}

function derUtcTime(date) {
  const pad = (n) => String(n).padStart(2, '0');
  const yy = String(date.getUTCFullYear()).slice(-2);
  const formatted =
    `${yy}${pad(date.getUTCMonth() + 1)}${pad(date.getUTCDate())}` +
    `${pad(date.getUTCHours())}${pad(date.getUTCMinutes())}${pad(date.getUTCSeconds())}Z`;
  return derTlv(0x17, Buffer.from(formatted, 'ascii'));
}

function derDistinguishedName({ commonName, organization, organizationalUnit }) {
  return derSeq(
    derSet(derSeq(derOid(OID_ORG_NAME), derUtf8String(organization))),
    derSet(derSeq(derOid(OID_ORG_UNIT), derUtf8String(organizationalUnit))),
    derSet(derSeq(derOid(OID_COMMON_NAME), derUtf8String(commonName)))
  );
}

function derExtension(oid, critical, valueDer) {
  return derSeq(
    ...(critical
      ? [derOid(oid), derBoolean(true), derOctetString(valueDer)]
      : [derOid(oid), derOctetString(valueDer)])
  );
}

function encodeIpv4(ip) {
  return Buffer.from(ip.split('.').map((octet) => Number.parseInt(octet, 10)));
}

function encodeIpv6Loopback() {
  const buf = Buffer.alloc(16, 0);
  buf[15] = 1;
  return buf;
}

function derSanExtension(dnsNames, ipAddresses) {
  const entries = [
    ...dnsNames.map((host) => derTlv(0x82, Buffer.from(host, 'ascii'))),
    ...ipAddresses.map((ip) =>
      derTlv(0x87, ip === '::1' ? encodeIpv6Loopback() : encodeIpv4(ip))
    )
  ];
  return derExtension(OID_EXT_SAN, false, derSeq(...entries));
}

function keyIdFromSpki(spkiDer) {
  return crypto.createHash('sha256').update(spkiDer).digest().subarray(0, 20);
}

function toPemCert(derBuffer) {
  const b64 = derBuffer.toString('base64').match(/.{1,64}/g)?.join('\n') ?? '';
  return `-----BEGIN CERTIFICATE-----\n${b64}\n-----END CERTIFICATE-----\n`;
}

function createSignedX509Certificate({
  subjectCn,
  issuerCn,
  organization = 'Ecoscan Botanical Telemetry',
  organizationalUnit = 'Post-Quantum Zero Trust',
  publicKey,
  issuerPublicKey,
  signingPrivateKey,
  signatureOid,
  hashAlgorithm,
  validityDays,
  isCa,
  dnsNames = DEFAULT_DNS_SANS,
  ipAddresses = DEFAULT_IP_SANS
}) {
  const notBefore = new Date(Date.now() - 5 * 60_000);
  const notAfter = new Date(Date.now() + validityDays * 86_400_000);
  const serial = crypto.randomBytes(16);
  serial[0] &= 0x7f;
  serial[0] |= 0x01;

  const spkiDer = publicKey.export({ format: 'der', type: 'spki' });
  const subjectKeyId = keyIdFromSpki(spkiDer);
  const issuerKeyId = keyIdFromSpki(
    (issuerPublicKey ?? publicKey).export({ format: 'der', type: 'spki' })
  );

  const signatureAlgorithm = derSeq(derOid(signatureOid));
  const basicConstraints = isCa
    ? derSeq(derBoolean(true), derInteger(0))
    : derSeq();
  const keyUsage = isCa
    ? derBitString(Buffer.from([0x06]), 1) // keyCertSign + cRLSign
    : derBitString(Buffer.from([0x80]), 7); // digitalSignature

  const extensions = [
    derExtension(OID_EXT_BASIC_CONSTRAINTS, true, basicConstraints),
    derExtension(OID_EXT_KEY_USAGE, true, keyUsage),
    derExtension(OID_EXT_SUBJECT_KEY_ID, false, derOctetString(subjectKeyId)),
    derExtension(OID_EXT_AUTH_KEY_ID, false, derSeq(derTlv(0x80, issuerKeyId)))
  ];

  if (!isCa) {
    extensions.push(
      derExtension(OID_EXT_EXTENDED_KEY_USAGE, false, derSeq(derOid(OID_EKU_SERVER_AUTH)))
    );
    extensions.push(derSanExtension(dnsNames, ipAddresses));
  }

  const tbsCertificate = derSeq(
    derTlv(0xa0, derInteger(2)),
    derInteger(serial),
    signatureAlgorithm,
    derDistinguishedName({ commonName: issuerCn, organization, organizationalUnit }),
    derSeq(derUtcTime(notBefore), derUtcTime(notAfter)),
    derDistinguishedName({ commonName: subjectCn, organization, organizationalUnit }),
    spkiDer,
    derTlv(0xa3, derSeq(...extensions))
  );

  const signature = crypto.sign(hashAlgorithm, tbsCertificate, signingPrivateKey);
  const certificateDer = derSeq(tbsCertificate, signatureAlgorithm, derBitString(signature));
  return toPemCert(certificateDer);
}

export function supportsMlDsa65() {
  try {
    const kp = crypto.generateKeyPairSync('ml-dsa-65');
    return kp.publicKey.asymmetricKeyType === 'ml-dsa-65';
  } catch {
    return false;
  }
}

export function computeCertSpkiSha256(certPem) {
  const x509 = new crypto.X509Certificate(certPem);
  const spkiDer = x509.publicKey.export({ format: 'der', type: 'spki' });
  return crypto.createHash('sha256').update(spkiDer).digest('base64');
}

function writeKeyFile(filePath, content) {
  fs.mkdirSync(path.dirname(filePath), { recursive: true });
  fs.writeFileSync(filePath, content, { mode: 0o600 });
}

function writeCertFile(filePath, content) {
  fs.mkdirSync(path.dirname(filePath), { recursive: true });
  fs.writeFileSync(filePath, content, { mode: 0o644 });
}

export function generateAllCerts(projectRoot, options = {}) {
  const certsDir = path.join(projectRoot, 'certs');
  const caDir = path.join(certsDir, 'ca');
  const serverDir = path.join(certsDir, 'server');
  const pqDir = path.join(certsDir, 'pq-mldsa65');

  const dnsNames = options.dnsNames ?? DEFAULT_DNS_SANS;
  const ipAddresses = options.ipAddresses ?? DEFAULT_IP_SANS;

  // 1) Browser & Nginx-compatible Self-Certified Root CA (ECDSA P-384 / SHA-384)
  //    Paired with TLS 1.3 NIST FIPS 203 X25519MLKEM768 hybrid Post-Quantum key exchange.
  const caPair = crypto.generateKeyPairSync('ec', { namedCurve: 'P-384' });
  const leafPair = crypto.generateKeyPairSync('ec', { namedCurve: 'P-384' });

  const caCertPem = createSignedX509Certificate({
    subjectCn: 'Ecoscan Post-Quantum Root CA',
    issuerCn: 'Ecoscan Post-Quantum Root CA',
    publicKey: caPair.publicKey,
    issuerPublicKey: caPair.publicKey,
    signingPrivateKey: caPair.privateKey,
    signatureOid: OID_ECDSA_WITH_SHA384,
    hashAlgorithm: 'sha384',
    validityDays: 3650,
    isCa: true
  });

  const leafCertPem = createSignedX509Certificate({
    subjectCn: 'localhost',
    issuerCn: 'Ecoscan Post-Quantum Root CA',
    publicKey: leafPair.publicKey,
    issuerPublicKey: caPair.publicKey,
    signingPrivateKey: caPair.privateKey,
    signatureOid: OID_ECDSA_WITH_SHA384,
    hashAlgorithm: 'sha384',
    validityDays: 365,
    isCa: false,
    dnsNames,
    ipAddresses
  });

  const caKeyPem = caPair.privateKey.export({ format: 'pem', type: 'pkcs8' });
  const leafKeyPem = leafPair.privateKey.export({ format: 'pem', type: 'pkcs8' });
  const fullChainPem = `${leafCertPem}${caCertPem}`;

  writeKeyFile(path.join(caDir, 'ecoscan-root-ca.key'), caKeyPem);
  writeCertFile(path.join(caDir, 'ecoscan-root-ca.crt'), caCertPem);
  writeKeyFile(path.join(serverDir, 'localhost.key'), leafKeyPem);
  writeCertFile(path.join(serverDir, 'localhost.crt'), leafCertPem);
  writeCertFile(path.join(serverDir, 'localhost-fullchain.pem'), fullChainPem);

  // 2) Pure Post-Quantum NIST FIPS 204 ML-DSA-65 Self-Certified Root CA + Leaf
  //    Generated automatically when Node / OpenSSL >= 3.5 supports ML-DSA-65.
  let mlDsaGenerated = false;
  if (supportsMlDsa65()) {
    const pqCaPair = crypto.generateKeyPairSync('ml-dsa-65');
    const pqLeafPair = crypto.generateKeyPairSync('ml-dsa-65');

    const pqCaCertPem = createSignedX509Certificate({
      subjectCn: 'Ecoscan FIPS-204 ML-DSA-65 Root CA',
      issuerCn: 'Ecoscan FIPS-204 ML-DSA-65 Root CA',
      publicKey: pqCaPair.publicKey,
      issuerPublicKey: pqCaPair.publicKey,
      signingPrivateKey: pqCaPair.privateKey,
      signatureOid: OID_ML_DSA_65,
      hashAlgorithm: null,
      validityDays: 3650,
      isCa: true
    });

    const pqLeafCertPem = createSignedX509Certificate({
      subjectCn: 'localhost',
      issuerCn: 'Ecoscan FIPS-204 ML-DSA-65 Root CA',
      publicKey: pqLeafPair.publicKey,
      issuerPublicKey: pqCaPair.publicKey,
      signingPrivateKey: pqCaPair.privateKey,
      signatureOid: OID_ML_DSA_65,
      hashAlgorithm: null,
      validityDays: 365,
      isCa: false,
      dnsNames,
      ipAddresses
    });

    writeKeyFile(
      path.join(pqDir, 'ecoscan-mldsa65-root-ca.key'),
      pqCaPair.privateKey.export({ format: 'pem', type: 'pkcs8' })
    );
    writeCertFile(path.join(pqDir, 'ecoscan-mldsa65-root-ca.crt'), pqCaCertPem);
    writeKeyFile(
      path.join(pqDir, 'localhost-mldsa65.key'),
      pqLeafPair.privateKey.export({ format: 'pem', type: 'pkcs8' })
    );
    writeCertFile(path.join(pqDir, 'localhost-mldsa65.crt'), pqLeafCertPem);
    writeCertFile(
      path.join(pqDir, 'localhost-mldsa65-fullchain.pem'),
      `${pqLeafCertPem}${pqCaCertPem}`
    );
    mlDsaGenerated = true;
  }

  return {
    certsDir,
    caCertPath: path.join(caDir, 'ecoscan-root-ca.crt'),
    leafCertPath: path.join(serverDir, 'localhost.crt'),
    leafKeyPath: path.join(serverDir, 'localhost.key'),
    fullChainPath: path.join(serverDir, 'localhost-fullchain.pem'),
    spkiSha256: computeCertSpkiSha256(leafCertPem),
    mlDsaGenerated
  };
}

function isCertValidSoon(certPath) {
  if (!fs.existsSync(certPath)) return false;
  try {
    const pem = fs.readFileSync(certPath, 'utf8');
    const x509 = new crypto.X509Certificate(pem);
    const expiresAt = Date.parse(x509.validTo);
    // Regenerate if expired or within 30 days of expiration
    return Number.isFinite(expiresAt) && expiresAt - Date.now() > 30 * 86_400_000;
  } catch {
    return false;
  }
}

export function ensureCerts(projectRoot, options = {}) {
  const caCertPath = path.join(projectRoot, 'certs/ca/ecoscan-root-ca.crt');
  const leafCertPath = path.join(projectRoot, 'certs/server/localhost.crt');
  const leafKeyPath = path.join(projectRoot, 'certs/server/localhost.key');
  const fullChainPath = path.join(projectRoot, 'certs/server/localhost-fullchain.pem');
  const mldsaLeafPath = path.join(projectRoot, 'certs/pq-mldsa65/localhost-mldsa65.crt');

  const needsMlDsa = supportsMlDsa65() && !isCertValidSoon(mldsaLeafPath);

  if (
    !options.force &&
    isCertValidSoon(caCertPath) &&
    isCertValidSoon(leafCertPath) &&
    fs.existsSync(leafKeyPath) &&
    fs.existsSync(fullChainPath) &&
    !needsMlDsa
  ) {
    return {
      certsDir: path.join(projectRoot, 'certs'),
      caCertPath,
      leafCertPath,
      leafKeyPath,
      fullChainPath,
      spkiSha256: computeCertSpkiSha256(fs.readFileSync(leafCertPath, 'utf8')),
      mlDsaGenerated: fs.existsSync(mldsaLeafPath)
    };
  }

  return generateAllCerts(projectRoot, options);
}

export function getHttpsServerOptions(projectRoot, profile = process.env.VITE_TLS_CERT_PROFILE) {
  const ensured = ensureCerts(projectRoot);
  const useMlDsa =
    profile === 'mldsa65' &&
    supportsMlDsa65() &&
    fs.existsSync(path.join(projectRoot, 'certs/pq-mldsa65/localhost-mldsa65.key'));

  const keyPath = useMlDsa
    ? path.join(projectRoot, 'certs/pq-mldsa65/localhost-mldsa65.key')
    : path.join(projectRoot, 'certs/server/localhost.key');
  const certPath = useMlDsa
    ? path.join(projectRoot, 'certs/pq-mldsa65/localhost-mldsa65-fullchain.pem')
    : path.join(projectRoot, 'certs/server/localhost-fullchain.pem');
  const caPath = useMlDsa
    ? path.join(projectRoot, 'certs/pq-mldsa65/ecoscan-mldsa65-root-ca.crt')
    : path.join(projectRoot, 'certs/ca/ecoscan-root-ca.crt');

  const leafPathForSpki = useMlDsa
    ? path.join(projectRoot, 'certs/pq-mldsa65/localhost-mldsa65.crt')
    : path.join(projectRoot, 'certs/server/localhost.crt');

  return {
    profile: useMlDsa ? 'mldsa65' : 'hybrid-pqc-x25519mlkem768',
    keyPath,
    certPath,
    caPath,
    spkiSha256: computeCertSpkiSha256(fs.readFileSync(leafPathForSpki, 'utf8')),
    key: fs.readFileSync(keyPath),
    cert: fs.readFileSync(certPath),
    ca: fs.readFileSync(caPath),
    minVersion: 'TLSv1.3',
    maxVersion: 'TLSv1.3',
    ecdhCurve: DEFAULT_PQC_ECDH_CURVES,
    ecdsaRootGenerated: true,
    mlDsaGenerated: ensured.mlDsaGenerated
  };
}
