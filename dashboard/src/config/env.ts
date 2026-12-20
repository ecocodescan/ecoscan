export type DataMode = 'mock' | 'api';

export interface RuntimeEnvConfig {
  readonly appName: string;
  readonly dataMode: DataMode;
  readonly apiBaseUrl: string;
  readonly apiTimeoutMs: number;
  readonly defaultPageSize: number;
  readonly enableMockFallback: boolean;
  readonly enforceHttps: boolean;
}

export interface WindowEnvOverrides {
  VITE_NEON_REALTIME_URL?: string;
  VITE_MOCK_PROFILE?: string;
  VITE_APP_NAME?: string;
  VITE_DATA_MODE?: string;
  VITE_API_BASE_URL?: string;
  VITE_API_TIMEOUT_MS?: string | number;
  VITE_DEFAULT_PAGE_SIZE?: string | number;
  VITE_ENABLE_MOCK_FALLBACK?: string | boolean;
  VITE_ENFORCE_HTTPS?: string | boolean;
}

declare global {
  interface Window {
    __ECOSCAN_ENV__?: WindowEnvOverrides;
  }
}

function parseDataMode(value: unknown): DataMode {
  return value == null || value === 'mock' ? 'mock' : 'api';
}

function parsePositiveInt(value: unknown, fallback: number): number {
  if (typeof value === 'number' && Number.isFinite(value) && value > 0) {
    return Math.floor(value);
  }
  if (typeof value === 'string' && value.trim().length > 0) {
    const parsed = Number.parseInt(value.trim(), 10);
    if (Number.isFinite(parsed) && parsed > 0) {
      return parsed;
    }
  }
  return fallback;
}

function parseBoolean(value: unknown, fallback: boolean): boolean {
  if (typeof value === 'boolean') return value;
  if (typeof value === 'string') {
    const normalized = value.trim().toLowerCase();
    if (normalized === 'true' || normalized === '1' || normalized === 'yes') return true;
    if (normalized === 'false' || normalized === '0' || normalized === 'no') return false;
  }
  return fallback;
}

function nonEmptyString(value: unknown): string | undefined {
  if (typeof value !== 'string') return undefined;
  const trimmed = value.trim();
  return trimmed.length > 0 ? trimmed : undefined;
}

function normalizeApiUrl(rawUrl: string, enforceHttps: boolean): string {
  if (!enforceHttps || rawUrl.startsWith('/')) {
    return rawUrl;
  }
  return rawUrl.replace(/^http:\/\//i, 'https://');
}

/**
 * Resolves frontend configuration with precedence:
 * container runtime overrides (`window.__ECOSCAN_ENV__`) -> Vite build-time env (`import.meta.env`) -> safe defaults.
 */
export function getEnvConfig(
  runtimeOverrides?: WindowEnvOverrides,
  buildEnv: Partial<Record<keyof WindowEnvOverrides, unknown>> = import.meta.env
): RuntimeEnvConfig {
  const winOverrides =
    runtimeOverrides ?? (typeof window !== 'undefined' ? window.__ECOSCAN_ENV__ : undefined) ?? {};

  const appName =
    nonEmptyString(winOverrides.VITE_APP_NAME) ??
    nonEmptyString(buildEnv.VITE_APP_NAME) ??
    'EcoScan Telemetry';

  const rawDataMode =
    nonEmptyString(winOverrides.VITE_DATA_MODE) ?? nonEmptyString(buildEnv.VITE_DATA_MODE);

  const enforceHttps = parseBoolean(
    winOverrides.VITE_ENFORCE_HTTPS ?? buildEnv.VITE_ENFORCE_HTTPS,
    true
  );

  const rawApiBaseUrl =
    nonEmptyString(winOverrides.VITE_API_BASE_URL) ??
    nonEmptyString(buildEnv.VITE_API_BASE_URL) ??
    'https://localhost:8443';

  const apiBaseUrl = normalizeApiUrl(rawApiBaseUrl, enforceHttps);

  const apiTimeoutMs = parsePositiveInt(
    winOverrides.VITE_API_TIMEOUT_MS ?? buildEnv.VITE_API_TIMEOUT_MS,
    15000
  );

  const defaultPageSize = parsePositiveInt(
    winOverrides.VITE_DEFAULT_PAGE_SIZE ?? buildEnv.VITE_DEFAULT_PAGE_SIZE,
    10
  );

  const enableMockFallback = parseBoolean(
    winOverrides.VITE_ENABLE_MOCK_FALLBACK ?? buildEnv.VITE_ENABLE_MOCK_FALLBACK,
    true
  );

  return {
    appName,
    dataMode: parseDataMode(rawDataMode),
    apiBaseUrl,
    apiTimeoutMs,
    defaultPageSize,
    enableMockFallback: parseDataMode(rawDataMode) === 'mock' && enableMockFallback,
    enforceHttps
  };
}
