import crypto from 'node:crypto';
import fs from 'node:fs';
import https from 'node:https';
import os from 'node:os';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  DEFAULT_PQC_ECDH_CURVES,
  ensureCerts,
  generateAllCerts,
  getHttpsServerOptions,
  supportsMlDsa65
} from '../../scripts/certs/pqcCertGenerator.mjs';

describe('Post-Quantum Self-Certified Root CA & TLS 1.3 certificates', () => {
  it('generates valid Root CA and SAN leaf certificate verifiable via X509Certificate', () => {
    const tmpRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'ecoscan-pqc-certs-'));
    try {
      const result = generateAllCerts(tmpRoot);

      const caPem = fs.readFileSync(result.caCertPath, 'utf8');
      const leafPem = fs.readFileSync(result.leafCertPath, 'utf8');

      const caCert = new crypto.X509Certificate(caPem);
      const leafCert = new crypto.X509Certificate(leafPem);

      expect(caCert.ca).toBe(true);
      expect(caCert.subject).toContain('EcoScan Post-Quantum Root CA');
      expect(leafCert.ca).toBe(false);
      expect(leafCert.checkIssued(caCert)).toBe(true);
      expect(leafCert.verify(caCert.publicKey)).toBe(true);
      expect(leafCert.subjectAltName).toContain('DNS:localhost');
      expect(leafCert.subjectAltName).toContain('DNS:ecoscan-frontend');
      expect(leafCert.subjectAltName).toContain('IP Address:127.0.0.1');
      expect(result.spkiSha256.length).toBeGreaterThan(20);

      if (supportsMlDsa65()) {
        const pqCaPem = fs.readFileSync(
          path.join(tmpRoot, 'certs/pq-mldsa65/ecoscan-mldsa65-root-ca.crt'),
          'utf8'
        );
        const pqLeafPem = fs.readFileSync(
          path.join(tmpRoot, 'certs/pq-mldsa65/localhost-mldsa65.crt'),
          'utf8'
        );
        const pqCa = new crypto.X509Certificate(pqCaPem);
        const pqLeaf = new crypto.X509Certificate(pqLeafPem);
        expect(pqCa.ca).toBe(true);
        expect(pqLeaf.verify(pqCa.publicKey)).toBe(true);
      }

      // Idempotent ensureCerts keeps the same leaf SPKI
      const second = ensureCerts(tmpRoot);
      expect(second.spkiSha256).toBe(result.spkiSha256);

      const tlsOpts = getHttpsServerOptions(tmpRoot);
      expect(tlsOpts.minVersion).toBe('TLSv1.3');
      expect(tlsOpts.ecdhCurve).toBe(DEFAULT_PQC_ECDH_CURVES);
      expect(https.Agent).toBeDefined();
    } finally {
      fs.rmSync(tmpRoot, { recursive: true, force: true });
    }
  });
});
