import { expect, test, signIn } from './standalone';
import { test as signedOut } from '@playwright/test';

test.describe('Ecoscan Dashboard End-to-End Flows', () => {
  test('matches the Stitch overview on a dark device', async ({
    page
  }) => {
    await page.emulateMedia({ colorScheme: 'dark' });
    await page.goto('/');

    await expect(
      page.getByRole('heading', { name: 'Organization Sustainability & Carbon Command Center' })
    ).toBeVisible();

    const nav = page.getByRole('navigation', { name: 'Primary Navigation' });
    const navChildren = nav.locator('> *');
    await expect(navChildren.nth(3)).toHaveText('Repositories');
    await expect(navChildren).toHaveCount(4);
    await expect(page.locator('body')).toHaveCSS('background-color', 'rgb(248, 250, 244)');
    await expect(page.getByTestId('mock-live-badge')).toHaveCount(0);
    await expect(page.getByText('32 engineering teams')).toBeVisible();
    await expect(page.getByLabel('Organization KPIs')).toContainText('Eco-Score');
    await expect(page.getByTestId('user-menu-btn')).toContainText('John Doe');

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
    await expect(page.getByTestId('pagination-info')).toContainText('of 32');

    await page.getByLabel('Filter by Quality Gate').selectOption('FAILED');
    await expect(page.locator('tbody tr').first()).toContainText('FAILED');

    await page.getByTestId('carbon-challenge-btn').click();
    await expect(page.getByRole('dialog')).toContainText('Carbon Challenge Baseline');
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog')).toBeHidden();
  });

  test('supports 32 engineering teams pagination, search, team registration, and team detail drill-down', async ({
    page
  }) => {
    await page.goto('/teams');

    await expect(page.getByTestId('pagination-info')).toHaveText('Showing 1–10 of 32');
    await page.getByTestId('pagination-next').click();
    await expect(page.getByTestId('pagination-info')).toHaveText('Showing 11–20 of 32');

    await page.getByTestId('teams-search').fill('Green Platform');
    await expect(page.getByTestId('pagination-info')).toHaveText('Showing 1–1 of 1');

    // Drill down to Team Detail
    await page.getByRole('link', { name: 'Green Platform' }).click();
    await expect(page).toHaveURL(/\/teams\/Green%20Platform/);
    await expect(page.getByRole('heading', { name: 'Green Platform' })).toBeVisible();

    // Register a new agile team via /teams/manage
    await page.goto('/teams/manage?mode=register');
    await page.getByLabel('Team Name').fill('Carbon Autopilot Squad');
    await page.getByLabel('Team Lead').fill('Nadia Okafor');
    await page.getByTestId('tf-submit-btn').click();

    await expect(page.getByTestId('form-feedback')).toContainText(
      'Carbon Autopilot Squad registered'
    );
    await page.getByRole('link', { name: 'View in Teams →' }).click();
    await expect(page.getByTestId('pagination-info')).toHaveText('Showing 1–10 of 33');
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
    await page.getByTestId('user-menu-btn').click();
    await page.getByRole('menuitem', { name: 'Sign Out' }).click();
    await expect(page.getByRole('heading', { name: 'Sign in to Ecoscan' })).toBeVisible();
    await signIn(page);
    await expect(page).toHaveURL(/\/$/);

    await page.getByTestId('user-menu-btn').click();
    await page.getByRole('menuitem', { name: 'Sign Out' }).click();
    await page.goto('/register');
    await expect(page.getByRole('heading', { name: 'Create your Ecoscan account' })).toBeVisible();

    await page.goto('/login');
    await signIn(page);
    await expect(page).toHaveURL(/\/$/);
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

signedOut('login masks the password again and keeps external return paths off the router', async ({ page }) => {
  await page.goto('/login?redirect=%2F%2Fexample.org%2F');
  const password = page.locator('#login-password');
  const toggle = page.getByRole('button', { name: 'Toggle password visibility' });
  await expect(password).toHaveAttribute('type', 'password');
  await toggle.click();
  await expect(password).toHaveAttribute('type', 'text');
  await toggle.click();
  await expect(password).toHaveAttribute('type', 'password');
  const origin = new URL(page.url()).origin;
  await signIn(page);
  await expect(page).toHaveURL(origin + '/');
  await expect(page.getByTestId('mock-live-badge')).toHaveCount(0);
});

signedOut('standalone login protects deep links, reloads and sign out', async ({ page }) => {
  await page.goto('/teams');
  await expect(page).toHaveURL(/login\?redirect=\/teams$/);
  await page.getByRole('button', { name: 'Continue with Google' }).click();
  await expect(page.getByRole('alert')).toBeVisible();
  await page.locator('#login-email').fill('admin');
  await page.locator('#login-password').fill('incorrect');
  await page.getByRole('button', { name: 'Sign In', exact: true }).click();
  await expect(page.getByRole('alert')).toContainText('Invalid username or password');
  await signIn(page);
  await expect(page).toHaveURL(/\/teams$/);
  await expect(page.getByTestId('teams-search')).toBeVisible();
  await page.reload();
  await expect(page.getByTestId('teams-search')).toBeVisible();
  await page.getByTestId('user-menu-btn').click();
  await expect(page.getByRole('menuitem')).toHaveCount(2);
  await expect(page.getByRole('menuitem', { name: 'Energy Methodology' })).toBeVisible();
  await page.getByRole('menuitem', { name: 'Sign Out' }).click();
  await expect(page).toHaveURL(/\/login$/);
  await page.goto('/');
  await expect(page).toHaveURL(/\/login$/);
});
