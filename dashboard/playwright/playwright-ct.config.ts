import path from 'node:path';
import { fileURLToPath, URL } from 'node:url';
import { defineConfig, devices } from '@playwright/experimental-ct-vue';
import vue from '@vitejs/plugin-vue';
import { getHttpsServerOptions } from '../scripts/certs/pqcCertGenerator.mjs';

const configDir = path.dirname(fileURLToPath(import.meta.url));
const projectRoot = path.resolve(configDir, '..');
const chromiumExecutablePath = process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH;
const tlsOptions = getHttpsServerOptions(projectRoot, process.env.VITE_TLS_CERT_PROFILE);

const ctHttpsOptions = {
  key: tlsOptions.key,
  cert: tlsOptions.cert,
  ca: tlsOptions.ca,
  minVersion: tlsOptions.minVersion,
  maxVersion: tlsOptions.maxVersion,
  ecdhCurve: tlsOptions.ecdhCurve
};

export default defineConfig({
  testDir: './ct',
  snapshotDir: './ct/__snapshots__',
  outputDir: './test-results/ct',
  timeout: 15000,
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 2 : 0,
  reporter: [['list'], ['html', { open: 'never', outputFolder: './reports/ct' }]],
  use: {
    baseURL: 'https://localhost:3100',
    ignoreHTTPSErrors: false,
    trace: 'on-first-retry',
    ctPort: 3100,
    ctTemplateDir: '.',
    launchOptions: {
      ...(chromiumExecutablePath ? { executablePath: chromiumExecutablePath } : {}),
      args: [`--ignore-certificate-errors-spki-list=${tlsOptions.spkiSha256}`]
    },
    ctViteConfig: {
      plugins: [vue()],
      resolve: {
        alias: {
          '@': fileURLToPath(new URL('../src', import.meta.url))
        }
      },
      server: {
        https: ctHttpsOptions
      },
      preview: {
        https: ctHttpsOptions
      }
    }
  },
  projects: [
    {
      name: 'chromium',
      use: { ...devices['Desktop Chrome'] }
    }
  ]
});
