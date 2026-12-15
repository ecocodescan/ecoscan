export const DEFAULT_PQC_ECDH_CURVES: string;
export const DEFAULT_DNS_SANS: string[];
export const DEFAULT_IP_SANS: string[];

export interface GeneratedCertSummary {
  certsDir: string;
  caCertPath: string;
  leafCertPath: string;
  leafKeyPath: string;
  fullChainPath: string;
  spkiSha256: string;
  mlDsaGenerated: boolean;
}

export interface HttpsServerTlsOptions {
  profile: 'mldsa65' | 'hybrid-pqc-x25519mlkem768';
  keyPath: string;
  certPath: string;
  caPath: string;
  spkiSha256: string;
  key: Buffer;
  cert: Buffer;
  ca: Buffer;
  minVersion: 'TLSv1.3';
  maxVersion: 'TLSv1.3';
  ecdhCurve: string;
  ecdsaRootGenerated: boolean;
  mlDsaGenerated: boolean;
}

export function supportsMlDsa65(): boolean;
export function computeCertSpkiSha256(certPem: string): string;
export function generateAllCerts(
  projectRoot: string,
  options?: { dnsNames?: string[]; ipAddresses?: string[] }
): GeneratedCertSummary;
export function ensureCerts(
  projectRoot: string,
  options?: { force?: boolean; dnsNames?: string[]; ipAddresses?: string[] }
): GeneratedCertSummary;
export function getHttpsServerOptions(
  projectRoot: string,
  profile?: string
): HttpsServerTlsOptions;
