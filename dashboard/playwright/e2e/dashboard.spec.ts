import { expect, test } from '@playwright/test';

test.describe('EcoScan Dashboard End-to-End Flows', () => {
  test('displays Overview with 28 agile teams and light-orange Live with Mock Data badge after Repositories', async ({
    page
  }) => {
    await page.goto('/');

    await expect(
      page.getByRole('heading', { name: 'Organization Sustainability & Carbon Command Center' })
    ).toBeVisible();

    const nav = page.getByRole('navigation', { name: 'Primary Navigation' });
    const navChildren = nav.locator('> *');
    await expect(navChildren.nth(3)).toHaveText('Repositories');
    await expect(navChildren.nth(4)).toHaveAttribute('data-testid', 'mock-live-badge');

    const mockBadge = page.getByTestId('mock-live-badge');
    await expect(mockBadge).toBeVisible();
    await expect(mockBadge).toContainText('Live with Mock Data');

    const badgeColors = await mockBadge.evaluate((el) => {
      const cs = window.getComputedStyle(el);
      return { bg: cs.backgroundColor, color: cs.color };
    });
    expect(badgeColors.bg).toBe('rgb(255, 234, 213)');
    expect(badgeColors.color).toBe('rgb(154, 52, 18)');

    await expect(page.getByText('28 engineering teams')).toBeVisible();

    // Real-World Sustainability Impact -> opens Energy Methodology modal
    await page.getByRole('button', { name: /Calculation Method/i }).click();
    await expect(page.getByRole('dialog')).toContainText('Energy Calculation Methodology');
    await page.getByRole('button', { name: 'Got it' }).click();
    await expect(page.getByRole('dialog')).toBeHidden();

    // Multi-metric trends chart timeframe & toggle interaction
    await page.getByRole('tab', { name: 'Full Year (MoM)' }).click();
    await expect(page.getByTestId('stock-chart-svg')).toContainText('Jan');
  });

  test('navigates Leaderboard filters, podium, and Carbon Challenge modal', async ({ page }) => {
    await page.goto('/leaderboard');

    await expect(page.getByRole('heading', { name: 'Green Engineering Leaderboard' })).toBeVisible();
    await expect(page.getByText('#1 · Gold Leaf')).toBeVisible();
    await expect(page.getByTestId('pagination-info')).toContainText('of 28');

    await page.getByLabel('Filter by Quality Gate').selectOption('FAILED');
    await expect(page.locator('tbody tr').first()).toContainText('FAILED');

    await page.getByTestId('carbon-challenge-btn').click();
    await expect(page.getByRole('dialog')).toContainText('Carbon Challenge Baseline');
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog')).toBeHidden();
  });

  test('supports 28 agile teams pagination, search, team registration, and team detail drill-down', async ({
    page
  }) => {
    await page.goto('/teams');

    await expect(page.getByTestId('pagination-info')).toHaveText('Showing 1–10 of 28');
    await page.getByTestId('pagination-next').click();
    await expect(page.getByTestId('pagination-info')).toHaveText('Showing 11–20 of 28');

    await page.getByTestId('teams-search').fill('Green FinOps Squad');
    await expect(page.getByTestId('pagination-info')).toHaveText('Showing 1–1 of 1');

    // Drill down to Team Detail
    await page.getByRole('link', { name: 'Green FinOps Squad' }).click();
    await expect(page).toHaveURL(/\/teams\/Green%20FinOps%20Squad/);
    await expect(page.getByRole('heading', { name: 'Green FinOps Squad' })).toBeVisible();

    // Register a new agile team via /teams/manage
    await page.goto('/teams/manage?mode=register');
    await page.getByLabel('Team Name').fill('Carbon Autopilot Squad');
    await page.getByLabel('Team Lead').fill('Nadia Okafor');
    await page.getByTestId('tf-submit-btn').click();

    await expect(page.getByTestId('form-feedback')).toContainText(
      'Carbon Autopilot Squad registered'
    );
    await page.getByRole('link', { name: 'View in Teams →' }).click();
    await expect(page.getByTestId('pagination-info')).toHaveText('Showing 1–10 of 29');
  });

  test('filters Repositories, inspects Repository Detail Quality Gate, Top Offending Modals, and Findings', async ({
    page
  }) => {
    await page.goto('/repositories');

    await page.getByTestId('repos-lang-filter').selectOption('Rust');
    await page.getByTestId('repos-search').fill('acme/payment-gateway');
    await page.getByRole('link', { name: 'View Repo' }).first().click();

    await expect(page).toHaveURL(/\/repositories\/detail\?repo=acme%2Fpayment-gateway/);
    await expect(page.getByRole('heading', { name: 'acme/payment-gateway' })).toBeVisible();
    await expect(page.getByTestId('repo-gate-badge')).toContainText('Quality Gate: PASSED');

    // Open Top Offending Files Modal
    await page.getByTestId('view-top-files-btn').click();
    await expect(page.getByRole('dialog')).toContainText('All Top Offending Files');
    await page.getByRole('button', { name: 'Close dialog' }).click();

    // Open Top Offending Rules Modal
    await page.getByTestId('view-top-rules-btn').click();
    await expect(page.getByRole('dialog')).toContainText('All Top Offending Rules');
    await page.getByRole('button', { name: 'Close dialog' }).click();

    // Filter findings table
    await page.getByLabel('Filter by severity').selectOption('HIGH');
    await expect(page.getByLabel('Repository Findings')).toContainText('HIGH');
  });

  test('supports Sign In, Register, and standalone overlay routes', async ({ page }) => {
    await page.goto('/login');
    await expect(page.getByRole('heading', { name: 'Sign in to EcoScan' })).toBeVisible();
    await page.getByRole('button', { name: 'Sign In' }).click();
    await expect(page).toHaveURL(/\/$/);

    await page.goto('/register');
    await expect(page.getByRole('heading', { name: 'Create your EcoScan account' })).toBeVisible();

    await page.goto('/methodology');
    await expect(
      page.getByRole('heading', { name: 'Energy Calculation Methodology' })
    ).toBeVisible();

    await page.goto('/carbon-challenge');
    await expect(page.getByRole('heading', { name: 'Carbon Challenge Baseline' })).toBeVisible();

    await page.goto('/repositories/offending-files?repo=acme%2Fpayment-gateway');
    await expect(page.getByRole('heading', { name: 'All Top Offending Files' })).toBeVisible();

    await page.goto('/repositories/offending-rules?repo=acme%2Fpayment-gateway');
    await expect(page.getByRole('heading', { name: 'All Top Offending Rules' })).toBeVisible();
  });
});

test('repository search clears a stale page and recovers from no matches', async ({ page }) => {
  await page.goto('/repositories');
  await page.getByTestId('pagination-next').click();
  const search = page.getByTestId('repos-search');
  await search.fill('no-matching-project-3482');
  await expect(page.getByTestId('pagination-info')).toHaveText('No matching repositories');
  await expect(page.getByRole('link', { name: 'View Repo' })).toHaveCount(0);
  await search.clear();
  await expect(page.getByTestId('pagination-prev')).toBeDisabled();
  await expect(page.getByRole('link', { name: 'View Repo' }).first()).toBeVisible();
});

test('keyboard users can open the methodology dialog and return to the menu trigger', async ({ page }) => {
  await page.goto('/');
  const trigger = page.getByTestId('user-menu-btn');
  await trigger.press('ArrowDown');
  const action = page.getByRole('menuitem', { name: 'Energy Methodology' });
  await expect(action).toBeFocused();
  await action.press('Enter');
  const modal = page.getByRole('dialog');
  const close = modal.getByRole('button', { name: 'Close dialog' });
  await expect(close).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(modal.getByRole('button', { name: 'Got it' })).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(close).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(trigger).toBeFocused();
});

test('sorting the repository score resets pagination and orders the visible values', async ({ page }) => {
  await page.goto('/repositories');
  await page.getByTestId('pagination-next').click();
  const header = page.getByRole('columnheader', { name: /Eco-Score/i });
  await expect(header).toHaveAttribute('aria-sort', 'descending');
  const scores = async () => (await page.locator('tbody tr td:nth-child(5)').allTextContents())
    .map(text => Number.parseFloat(text.trim()));
  await header.getByRole('button').click();
  await expect(header).toHaveAttribute('aria-sort', 'ascending');
  await expect(page.getByTestId('pagination-prev')).toBeDisabled();
  const ascending = await scores();
  expect(ascending).toHaveLength(10);
  expect(ascending).toEqual([...ascending].sort((a, b) => a - b));
  await header.getByRole('button').click();
  await expect(header).toHaveAttribute('aria-sort', 'descending');
  const descending = await scores();
  expect(descending).toEqual([...descending].sort((a, b) => b - a));
});

test('mobile repository detail reload preserves the encoded repository name', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/repositories');
  await page.getByTestId('repos-search').fill('acme/payment-gateway');
  await page.getByRole('link', { name: 'View Repo' }).first().click();
  await expect(page).toHaveURL(/repo=acme%2Fpayment-gateway/);
  await page.reload();
  await expect(page.getByRole('heading', { name: 'acme/payment-gateway' })).toBeVisible();
  await page.getByRole('navigation', { name: 'Breadcrumb' })
    .getByRole('link', { name: 'Repositories' }).click();
  await expect(page).toHaveURL(/\/repositories$/);
});

test('login masks the password again and keeps external return paths off the router', async ({ page }) => {
  await page.goto('/login?redirect=%2F%2Fexample.org%2F');
  const password = page.locator('#login-password');
  const toggle = page.getByRole('button', { name: 'Toggle password visibility' });
  await expect(password).toHaveAttribute('type', 'password');
  await toggle.click();
  await expect(password).toHaveAttribute('type', 'text');
  await toggle.click();
  await expect(password).toHaveAttribute('type', 'password');
  const origin = new URL(page.url()).origin;
  await page.locator('button[type=submit]').click();
  await expect(page).toHaveURL(origin + '/');
  await expect(page.getByTestId('mock-live-badge')).toBeVisible();
});
