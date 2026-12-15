import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { generateAllCerts } from './pqcCertGenerator.mjs';

const projectRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const result = generateAllCerts(projectRoot);

console.log('Generated EcoScan Self-Certified Root CA & Post-Quantum TLS 1.3 certificates:');
console.log(`- Root CA:     ${result.caCertPath}`);
console.log(`- Server Cert: ${result.leafCertPath}`);
console.log(`- Full Chain:  ${result.fullChainPath}`);
console.log(`- SPKI SHA256: ${result.spkiSha256}`);
console.log(
  `- FIPS-204 ML-DSA-65 CA & Leaf: ${
    result.mlDsaGenerated
      ? path.join(result.certsDir, 'pq-mldsa65')
      : 'skipped (requires OpenSSL >= 3.5)'
  }`
);
