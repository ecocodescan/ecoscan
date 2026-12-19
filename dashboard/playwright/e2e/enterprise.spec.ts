import { test, expect } from './standalone';

test('large mock uses bounded visible pages and supports deep links', async ({ page }) => {
  await page.goto('/repositories?size=25');
  await expect(page.locator('tbody tr')).toHaveCount(25);
  await page.getByRole('button', { name: 'Next' }).click();
  await expect(page).toHaveURL(/page=2/);
  const name = await page.locator('tbody tr').first().getByRole('link').first().innerText();
  await page.reload();
  await expect(page.locator('tbody tr').first()).toContainText(name);
  await page.getByTestId('repos-search').fill(name);
  await expect(page).not.toHaveURL(/page=2/);
  await expect(page.locator('tbody tr').first()).toContainText(name);
  await page.goto('/repositories?gate=PENDING');
  await expect(page.locator('tbody tr').first()).toContainText('PENDING');
});
test('search beyond the 200 finding preview', async ({ page }) => {
  await page.goto('/findings?search=component-2499');
  await expect(page.getByText(/src\/component-2499/).first()).toBeVisible();
});
test('large overview can load without long layout shifts', async ({ page }) => {
  await page.addInitScript(() => {
    const values = { lcp: 0, cls: 0 };
    Object.assign(window, { ecoVitals: values });
    new PerformanceObserver((list) => {
      for (const entry of list.getEntries()) values.lcp = entry.startTime;
    }).observe({ type: 'largest-contentful-paint', buffered: true });
    new PerformanceObserver((list) => {
      for (const entry of list.getEntries() as (PerformanceEntry & {
        hadRecentInput: boolean;
        value: number;
      })[])
        if (!entry.hadRecentInput) values.cls += entry.value;
    }).observe({ type: 'layout-shift', buffered: true });
  });
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Organization Sustainability & Carbon Command Center' })).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
  await page.mouse.click(1, 1);
  const data = await page.evaluate(
    () => (window as Window & { ecoVitals?: { lcp: number; cls: number } }).ecoVitals
  );
  expect(data?.lcp).toBeGreaterThan(0);
  expect(data?.lcp).toBeLessThanOrEqual(2500);
  expect(data?.cls).toBeLessThanOrEqual(0.1);
});
