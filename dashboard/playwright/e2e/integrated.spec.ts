import { randomUUID } from 'node:crypto';
import { expect, test, type Page } from '@playwright/test';

test.skip(process.env.PLAYWRIGHT_API !== '1', 'Requires the local API profile');

async function register(page: Page, name: string) {
  await page.goto('/register');
  await page.locator('#reg-name').fill(name);
  const email = randomUUID() + '@example.org';
  const password = randomUUID() + 'Z9!';
  await page.locator('#reg-email').fill(email);
  await page.locator('#reg-org').fill(process.env.ECOSCAN_ORG || 'acme');
  await page.locator('#reg-password').fill(password);
  await page.locator('button[type=submit]').click();
  await expect(page.getByTestId('user-menu-btn')).toBeVisible();
  return { email, password };
}

test('register, reload from secure cookie and fail closed on a live API outage', async ({
  page
}) => {
  await register(page, 'Dashboard Tester');
  const nav = page.getByRole('navigation', { name: 'Primary Navigation' });
  await expect(nav).toBeVisible();
  await expect(page.getByTestId('mock-live-badge')).toHaveCount(0);
  expect(await page.evaluate(() => localStorage.getItem('ecoscan.session'))).toBeNull();
  await page.reload();
  await expect(nav).toBeVisible();
  await page.route('**/api/v1/overview', (route) =>
    route.fulfill({ status: 503, json: { message: 'Unavailable' } })
  );
  await page.reload();
  await expect(page.getByRole('button', { name: 'Retry' })).toBeVisible();
  await expect(page.getByTestId('mock-live-badge')).toHaveCount(0);
});

test('a failed login stays signed out and preserves the protected destination', async ({
  page
}) => {
  await page.goto('/teams');
  await expect(page).toHaveURL(/login\?redirect=/);
  await page.locator('#login-email').fill(randomUUID() + '@example.org');
  await page.locator('#login-password').fill('InvalidPassword2!');
  await page.getByRole('button', { name: 'Sign In', exact: true }).click();
  await expect(page.getByTestId('auth-error')).toBeVisible();
  await expect(page.getByTestId('mock-live-badge')).toHaveCount(0);
  await expect(page.getByTestId('user-menu-btn')).toHaveCount(0);
});

test('sign out expires the session and blocks a fresh protected navigation', async ({ page }) => {
  await register(page, 'Logout Tester');
  await page.getByTestId('user-menu-btn').click();
  await page.getByRole('menuitem', { name: 'Sign Out' }).click();
  await expect(page).toHaveURL(/\/login$/);
  await page.goto('/repositories');
  await expect(page).toHaveURL(/login\?redirect=/);
  await expect(page.getByTestId('user-menu-btn')).toHaveCount(0);
});

test('developers see a read-only directory and cannot open the management route', async ({
  page
}) => {
  await register(page, 'Directory Reader');
  await page.getByTestId('user-menu-btn').click();
  // The first account in a fresh local organization bootstraps its owner.
  if (
    await page
      .getByRole('menu')
      .getByText(/org_admin/)
      .count()
  ) {
    await page.getByRole('menuitem', { name: 'Sign Out' }).click();
    await expect(page).toHaveURL(/\/login$/);
    await register(page, 'Second Reader');
  }
  await page.goto('/teams/manage?mode=register');
  await expect(page).toHaveURL(/\/teams$/);
  await expect(page.getByTestId('teams-search')).toBeVisible();
  await expect(page.locator('a[href*="/teams/manage"]')).toHaveCount(0);
});

test('Retry restores the real directory after a temporary service failure', async ({ page }) => {
  await register(page, 'Retry Tester');
  const endpoints = '**/api/v1/repositories?*';
  await page.route(endpoints, (route) =>
    route.fulfill({
      status: 503,
      json: { status: 503, code: 'SERVICE_UNAVAILABLE', message: 'Directory unavailable' }
    })
  );
  await page.goto('/repositories');
  const alert = page.getByRole('alert');
  await expect(alert).toContainText('Directory unavailable');
  await expect(page.locator('tbody tr')).toHaveCount(0);
  await page.unroute(endpoints);
  const loaded = page.waitForResponse(
    (r) => new URL(r.url()).pathname === '/api/v1/repositories' && r.status() === 200
  );
  await alert.getByRole('button', { name: 'Retry' }).click();
  await loaded;
  await expect(alert).toHaveCount(0);
  await expect(page.getByTestId('repos-search')).toBeVisible();
  await expect(page.getByTestId('mock-live-badge')).toHaveCount(0);
});

test('loading the overview and one directory never drains the remaining pages', async ({
  page
}) => {
  let calls = 0;
  await page.route('**/api/v1/teams?*', (route) => {
    calls++;
    return route.fulfill({ json: { items: [], total: 1000, nextCursor: 'next' } });
  });
  await register(page, 'Pagination Tester');
  await expect(page.getByRole('region', { name: 'Overview Banner' })).toBeVisible();
  expect(calls).toBe(0);
  await page.goto('/teams');
  await expect(page.getByTestId('pagination-info').filter({ hasText: /of 1000/ })).toBeVisible();
  expect(calls).toBe(1);
});

test('a successful login returns to the requested directory after sign out', async ({ page }) => {
  const credentials = await register(page, 'Return Tester');
  await page.getByTestId('user-menu-btn').click();
  await page.getByRole('menuitem', { name: 'Sign Out' }).click();
  await expect(page).toHaveURL(/\/login$/);
  await page.goto('/repositories');
  await expect(page).toHaveURL(/login\?redirect=/);
  await page.locator('#login-email').fill(credentials.email);
  await page.locator('#login-password').fill(credentials.password);
  await page.locator('button[type=submit]').click();
  await expect(page).toHaveURL(/\/repositories$/);
  await expect(page.getByTestId('repos-search')).toBeVisible();
  await expect(page.getByTestId('user-menu-btn')).toContainText('Return Tester');
});

test('clearing the refresh cookie prevents session recovery on reload', async ({
  page,
  context
}) => {
  await register(page, 'Cookie Tester');
  const cookies = await context.cookies();
  expect(
    cookies.some((cookie) => cookie.httpOnly && cookie.secure && cookie.path.includes('auth'))
  ).toBe(true);
  await context.clearCookies();
  await page.reload();
  await expect(page).toHaveURL(/\/login(?:\?|$)/);
  await expect(page.getByTestId('user-menu-btn')).toHaveCount(0);
  await expect(page.locator('#login-email')).toHaveValue('');
  await expect(page.locator('#login-password')).toHaveValue('');
});

test('persisted scan appears in the live directory with its gate and finding after reload', async ({
  page
}) => {
  const credentials = await register(page, 'Scan Reporter');
  const repository = 'browser/' + randomUUID();
  const status = await page.evaluate(
    async ({ credentials, repository }) => {
      // Keep both the token and cookie in the browser. The proxy forwards the write to the local API.
      const login = await fetch('/api/v1/auth/login', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(credentials)
      });
      if (!login.ok) return login.status;
      const { accessToken, organization } = await login.json();
      const result = await fetch('/api/v1/scans', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', Authorization: 'Bearer ' + accessToken },
        body: JSON.stringify({
          organization,
          repository,
          team: 'UI Verification',
          language: 'Rust',
          durationMs: 25,
          filesScanned: 2,
          linesScanned: 150,
          ecoScore: 72,
          scanScope: 'repository',
          rulesetVersion: 'browser-test',
          methodologyVersion: 'ecoscan-1',
          carbonModel: {
            profile: 'test',
            pue: 1.2,
            annualRequests: 5000000,
            energyKwh: 20,
            operationalKwh: 20,
            operationalKg: 4,
            embodiedKg: 1,
            gridGPerKwh: 200,
            avoidableKwh: 2
          },
          findings: [
            {
              ruleId: 'ES-RS-01',
              ruleName: 'Redundant slice copy',
              severity: 'LOW',
              filePath: 'src/lib.rs',
              line: 8,
              column: 2,
              suggestedFix: 'Read the slice length directly'
            }
          ]
        })
      });
      return result.status;
    },
    { credentials, repository }
  );
  expect(status).toBe(201);
  await page.goto('/repositories');
  await page.getByTestId('repos-search').fill(repository);
  await page.getByRole('table').getByRole('link', { name: repository, exact: true }).click();
  await expect(page).toHaveURL(
    (url) => url.pathname === '/repositories/detail' && url.searchParams.get('repo') === repository
  );
  await expect(page.getByLabel('Repository Findings')).toContainText('ES-RS-01');
  await page.reload();
  await expect(page.getByRole('heading', { name: repository })).toBeVisible();
  await expect(page.getByTestId('repo-gate-badge')).toContainText('FAILED');
  const findings = page.getByLabel('Repository Findings');
  await expect(findings).toContainText('ES-RS-01');
  await expect(findings).toContainText('Redundant slice copy');
  await page.goto('/findings?repo=' + encodeURIComponent(repository));
  await page.getByRole('button', { name: 'ES-RS-01' }).click();
  await page.getByLabel('Assign to').fill(credentials.email);
  await page.getByLabel('Disposition').selectOption('in_progress');
  await page.getByText('Save review').click();
  await expect(page.locator('tbody')).toContainText(credentials.email);
  await page.reload();
  await expect(page.locator('tbody')).toContainText('in_progress');
  await page.goto('/repositories/detail?repo=' + encodeURIComponent(repository));
  await expect(page.getByLabel('Repository KPIs')).toContainText('Month Trend');
  await expect(page.getByLabel('Repository KPIs').getByTestId('kpi-trend-footer').first()).toContainText('—');
  await expect(page.getByLabel('Real-World Sustainability Impact')).toContainText('— kWh saved');
  await expect(page.getByTestId('stock-chart-svg')).toBeVisible();
  await expect(page.getByTestId('chart-tooltip')).toContainText('72');
  await expect(page.getByTestId('stock-chart-svg').locator('polyline')).toHaveCount(0);
  await page.goto('/scans?repo=' + encodeURIComponent(repository));
  await page.getByRole('button', { name: 'Set baseline' }).click();
  await page.getByRole('button', { name: new RegExp(repository) }).click();
  await page.getByRole('button', { name: 'Compare occurrences' }).click();
  await expect(page.getByText(/ES-RS-01 · 0 added · 1 persisting · 0 resolved/)).toBeVisible();
  await page.goto('/sustainability?repo=' + encodeURIComponent(repository));
  await page.getByText('Record a measured window').click();
  const fields = {
    windowStart: '2025-02-01T01:00',
    measuredAt: '2025-02-01T02:00',
    energySource: 'Benchmark meter',
    intensitySource: 'Grid fixture',
    boundary: 'Worker',
    energyErrorKwh: '0.1',
    energyKwh: '2',
    requests: '2000',
    embodiedG: '20',
    gridGPerKwh: '100'
  };
  for (const [name, value] of Object.entries(fields))
    await page.locator('input[name="' + name + '"]').fill(value);
  await page.getByRole('button', { name: 'Record for ' + repository }).click();
  await expect(page.getByText(/Benchmark meter.*110 g CO₂e/)).toBeVisible();
  await expect(page.getByTestId('mock-live-badge')).toHaveCount(0);
});

test('the overview shows API totals even when coverage is unavailable', async ({ page }) => {
  const response = page.waitForResponse(
    (r) => r.url().endsWith('/api/v1/overview') && r.status() === 200
  );
  await register(page, 'Coverage Reader');
  const data = await (await response).json();
  const banner = page.getByRole('region', { name: 'Overview Banner' });
  const totals = `${data.teamsCount} engineering teams and ${data.reposCount} repositories`;
  await expect(banner).toContainText(totals);
  await page.route('**/api/v1/repositories/coverage', (route) =>
    route.fulfill({ status: 503, json: { message: 'Unavailable' } })
  );
  await page.reload();
  await expect(banner).toContainText(totals);
  await expect(page.getByTestId('mock-live-badge')).toHaveCount(0);
});
