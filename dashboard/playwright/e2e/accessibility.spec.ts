import AxeBuilder from '@axe-core/playwright';
import { expect, test } from './standalone';

const ROUTES_TO_AUDIT = [
  '/',
  '/leaderboard',
  '/teams',
  '/teams/Green%20Platform',
  '/teams/manage?mode=register',
  '/repositories',
  '/repositories/detail?repo=acme%2Fpayment-gateway',
  '/findings', '/scans', '/governance', '/administration', '/reports', '/sustainability',
  '/login'
];

test.describe('WCAG 2.2 Accessibility & High-Contrast Compliance', () => {
  test('toggles WCAG 2.2 high-contrast mode, updates live region, and persists across navigation', async ({
    page
  }) => {
    await page.goto('/');

    const a11yToggle = page.getByTestId('a11y-toggle');
    await expect(a11yToggle).toHaveAttribute('aria-checked', 'false');
    await a11yToggle.click();

    await expect(a11yToggle).toHaveAttribute('aria-checked', 'true');
    await expect(page.locator('body')).toHaveClass(/a11y-high-contrast/);
    await expect(page.locator('#sr-live-region')).toContainText('Accessibility mode turned ON');

    await page.getByRole('link', { name: 'Teams', exact: true }).click();
    await expect(page.locator('body')).toHaveClass(/a11y-high-contrast/);
    await expect(page.getByTestId('a11y-toggle')).toHaveAttribute('aria-checked', 'true');
  });

  test('provides working keyboard Skip to main content link', async ({ page }) => {
    await page.goto('/');
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    await page.keyboard.press('Tab');
    const skipLink = page.getByRole('link', { name: 'Skip to main content' });
    await expect(skipLink).toBeFocused();
    await skipLink.click();
    await expect(page.locator('#main-content')).toBeFocused();
  });

  for (const routePath of ROUTES_TO_AUDIT) {
    test(`passes axe-core WCAG 2.1/2.2 AA audit on ${routePath}`, async ({ page }) => {
      if (routePath === '/login') {
        await page.getByTestId('user-menu-btn').click();
        await page.getByRole('menuitem', { name: 'Sign Out' }).click();
        await expect(page).toHaveURL(/\/login$/);
      }
      await page.goto(routePath);
      await page.waitForLoadState('networkidle');

      // Bridge minor Page type delta between @playwright/test@1.62.1 and @axe-core/playwright's bundled types.
      const axePage = page as unknown as ConstructorParameters<typeof AxeBuilder>[0]['page'];
      const results = await new AxeBuilder({ page: axePage })
        .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa'])
        .analyze();

      expect(results.violations).toEqual([]);
    });
  }
});
