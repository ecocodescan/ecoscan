/// <reference types="vite/client" />

interface ImportMetaEnv {
  readonly VITE_MOCK_PROFILE?: string;
  readonly VITE_APP_NAME?: string;
  readonly VITE_DATA_MODE?: 'mock' | 'api';
  readonly VITE_API_BASE_URL?: string;
  readonly VITE_API_TIMEOUT_MS?: string;
  readonly VITE_DEFAULT_PAGE_SIZE?: string;
  readonly VITE_ENABLE_MOCK_FALLBACK?: string;
  readonly VITE_ENFORCE_HTTPS?: string;
  readonly VITE_TLS_CERT_PROFILE?: 'hybrid' | 'mldsa65';
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}
