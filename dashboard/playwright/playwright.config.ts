import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { defineConfig, devices } from '@playwright/test';
import {
  computeCertSpkiSha256,
  getHttpsServerOptions
} from '../scripts/certs/pqcCertGenerator.mjs';

const configDir = path.dirname(fileURLToPath(import.meta.url));
const projectRoot = path.resolve(configDir, '..');
const externalBaseUrl = process.env.PLAYWRIGHT_BASE_URL;
const chromiumExecutablePath = process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH;
const spkiCertPath = process.env.PLAYWRIGHT_SPKI_CERT_PATH;
const spkiPin =
  spkiCertPath && fs.existsSync(spkiCertPath)
    ? computeCertSpkiSha256(fs.readFileSync(spkiCertPath, 'utf8'))
    : getHttpsServerOptions(projectRoot, process.env.VITE_TLS_CERT_PROFILE).spkiSha256;

export default defineConfig({
  testDir: './e2e',
  outputDir: './test-results/e2e',
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 2 : 0,
  reporter: [['list'], ['html', { open: 'never', outputFolder: './reports/e2e' }]],
  use: {
    baseURL: externalBaseUrl || 'https://localhost:4173',
    ignoreHTTPSErrors: process.env.PLAYWRIGHT_IGNORE_HTTPS_ERRORS === 'true' || (process.env.ECOSCAN_MATRIX==='1' && process.env.PLAYWRIGHT_API==='0'),
    trace: 'on-first-retry',
    launchOptions: {
      ...(chromiumExecutablePath ? { executablePath: chromiumExecutablePath } : {}),
      args: [`--ignore-certificate-errors-spki-list=${spkiPin}`]
    }
  },
  projects: process.env.ECOSCAN_MATRIX==='1' ? [
    {name:'firefox',use:{...devices['Desktop Firefox'],launchOptions:{args:[]}}},
    {name:'webkit',use:{...devices['Desktop Safari'],launchOptions:{args:[]}}},
    {name:'mobile-safari',use:{...devices['iPhone 13'],launchOptions:{args:[]}}},
    {name:'mobile-chrome',use:{...devices['Pixel 5']}}
  ] : [
    {
      name: 'chromium',
      use: { ...devices['Desktop Chrome'] }
    }
  ],
  ...(externalBaseUrl
    ? {}
    : {
        webServer: {
          command: 'npm run dev -- --host localhost --port 4173 --strictPort',
          cwd: projectRoot,
          env: {
            ...process.env,
            PLAYWRIGHT_TEST: '1'
          },
          url: 'https://localhost:4173',
          ignoreHTTPSErrors: true,
          reuseExistingServer: !process.env.CI,
          timeout: 60000
        }
      })
});
