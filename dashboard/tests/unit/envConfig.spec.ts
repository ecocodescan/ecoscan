import { describe, expect, it } from 'vitest';
import { getEnvConfig } from '@/config/env';

describe('getEnvConfig', () => {
  it('returns HTTPS-enforced safe default configuration when no overrides are supplied', () => {
    const config = getEnvConfig({}, {});
    expect(config).toEqual({
      appName: 'Ecoscan Telemetry',
      dataMode: 'mock',
      apiBaseUrl: 'https://localhost:8443',
      apiTimeoutMs: 15000,
      defaultPageSize: 10,
      enableMockFallback: true,
      enforceHttps: true
    });
  });

  it('reads build-time Vite environment variables when runtime overrides are absent', () => {
    const config = getEnvConfig(
      {},
      {
        VITE_APP_NAME: 'Ecoscan Staging',
        VITE_DATA_MODE: 'api',
        VITE_API_BASE_URL: 'https://api.staging.ecoscan.internal',
        VITE_API_TIMEOUT_MS: '8500',
        VITE_DEFAULT_PAGE_SIZE: '25',
        VITE_ENABLE_MOCK_FALLBACK: 'false',
        VITE_ENFORCE_HTTPS: 'true'
      }
    );

    expect(config).toEqual({
      appName: 'Ecoscan Staging',
      dataMode: 'api',
      apiBaseUrl: 'https://api.staging.ecoscan.internal',
      apiTimeoutMs: 8500,
      defaultPageSize: 25,
      enableMockFallback: false,
      enforceHttps: true
    });
  });

  it('upgrades http API URLs to https when VITE_ENFORCE_HTTPS is enabled and keeps relative paths intact', () => {
    const upgraded = getEnvConfig({ VITE_API_BASE_URL: 'http://localhost:8443' }, {});
    expect(upgraded.apiBaseUrl).toBe('https://localhost:8443');

    const relative = getEnvConfig({ VITE_API_BASE_URL: '/' }, {});
    expect(relative.apiBaseUrl).toBe('/');

    const explicitHttp = getEnvConfig(
      { VITE_API_BASE_URL: 'http://localhost:8081', VITE_ENFORCE_HTTPS: 'false' },
      {}
    );
    expect(explicitHttp.apiBaseUrl).toBe('http://localhost:8081');
  });

  it('prioritizes container runtime window.__ECOSCAN_ENV__ overrides over build-time values', () => {
    const config = getEnvConfig(
      {
        VITE_DATA_MODE: 'api',
        VITE_API_BASE_URL: 'https://ecoscan-api:8443',
        VITE_API_TIMEOUT_MS: '20000',
        VITE_ENABLE_MOCK_FALLBACK: 'false'
      },
      {
        VITE_DATA_MODE: 'mock',
        VITE_API_BASE_URL: 'https://localhost:8443',
        VITE_API_TIMEOUT_MS: '15000',
        VITE_ENABLE_MOCK_FALLBACK: 'true'
      }
    );

    expect(config.dataMode).toBe('api');
    expect(config.apiBaseUrl).toBe('https://ecoscan-api:8443');
    expect(config.apiTimeoutMs).toBe(20000);
    expect(config.enableMockFallback).toBe(false);
  });

  it('falls back safely on invalid numeric values and unknown data modes', () => {
    const config = getEnvConfig(
      {
        VITE_DATA_MODE: 'invalid-mode',
        VITE_API_TIMEOUT_MS: '-100',
        VITE_DEFAULT_PAGE_SIZE: 'not-a-number'
      },
      {}
    );

    expect(config.dataMode).toBe('api');
    expect(config.enableMockFallback).toBe(false);
    expect(config.apiTimeoutMs).toBe(15000);
    expect(config.defaultPageSize).toBe(10);
  });
});
