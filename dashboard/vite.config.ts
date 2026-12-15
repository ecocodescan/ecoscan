import path from 'node:path';
import { fileURLToPath, URL } from 'node:url';
import { defineConfig } from 'vite';
import vue from '@vitejs/plugin-vue';
import { getHttpsServerOptions } from './scripts/certs/pqcCertGenerator.mjs';

const projectRoot = path.dirname(fileURLToPath(import.meta.url));

function resolveViteHttpsConfig() {
  const tls = getHttpsServerOptions(projectRoot, process.env.VITE_TLS_CERT_PROFILE);
  return {
    key: tls.key,
    cert: tls.cert,
    ca: tls.ca,
    minVersion: tls.minVersion,
    maxVersion: tls.maxVersion,
    ecdhCurve: tls.ecdhCurve
  };
}

const shouldOpenHttps = !process.env.CI && !process.env.PLAYWRIGHT_TEST;

export default defineConfig(({ command }) => {
  const httpsOptions = command === 'serve' ? resolveViteHttpsConfig() : undefined;
  return {
    plugins: [vue()],
    resolve: {
      alias: {
        '@': fileURLToPath(new URL('./src', import.meta.url))
      }
    },
    server: {
      host: 'localhost',
      port: 5173,
      https: httpsOptions,
      open: shouldOpenHttps ? 'https://localhost:5173' : false
    },
    preview: {
      host: 'localhost',
      port: 4173,
      https: httpsOptions,
      open: shouldOpenHttps ? 'https://localhost:4173' : false
    }
  };
});
