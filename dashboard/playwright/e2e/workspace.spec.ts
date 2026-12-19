import { test, expect } from './standalone';
import { test as signedOut } from '@playwright/test';
test.skip(process.env.PLAYWRIGHT_API === '1', 'Standalone profile');
test('command palette opens and closes with keyboard', async ({ page }) => {
  await page.goto('/reports');
  await expect(page.getByRole('button', { name: /Menu & search/ })).toBeVisible();
  await page.keyboard.press('Control+k');
  const dialog = page.getByRole('dialog');
  await expect(dialog).toBeVisible();
  await dialog.getByRole('searchbox').fill('payment-gateway');
  await expect(dialog.getByText('acme/payment-gateway').first()).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
});
test('updates a finding and displays its history', async ({ page }) => {
  await page.goto('/findings');
  const row = page.locator('tbody tr').first();
  await row.getByRole('button').click();
  await page.getByLabel('Assign to').fill('owner@example.org');
  await page.getByLabel('Disposition').selectOption('in_progress');
  await page.getByLabel('Comment').fill('Inspect allocation');
  await page.getByText('Save review').click();
  await expect(row).toContainText('owner@example.org');
  await row.getByRole('button').click();
  await expect(page.getByRole('dialog')).toContainText('Inspect allocation');
});
test('catalog preserves language variants and exposes examples', async ({ page }) => {
  await page.goto('/governance?rule=ES-RS-04');
  await page
    .getByText(/ES-RS-04 · rust/)
    .first()
    .click();
  await expect(page.getByText('Pattern to review').first()).toBeVisible();
});
test('compares scans and opens recorded evidence', async ({ page }) => {
  await page.goto('/scans?repo=acme%2Fpayment-gateway');
  await page.getByRole('button', { name: 'Set baseline' }).last().click();
  await page
    .getByRole('button', { name: /acme\/payment-gateway/ })
    .first()
    .click();
  await expect(page.getByText('Findings recorded in this scan')).toBeVisible();
  await page.getByText('Explore SCI').click();
  await expect(page.getByRole('heading', { name: 'SCI Explorer' })).toBeVisible();
});
test('dismissed demo API keys leave no secret in storage', async ({ page }) => {
  await page.goto('/administration');
  await page.getByLabel('Name', { exact: true }).fill('browser-ci');
  await page.getByText('Create key').click();
  const secret = await page.locator('code').innerText();
  await page.getByText('Dismiss secret').click();
  await expect(page.locator('code')).toHaveCount(0);
  expect(await page.evaluate(() => JSON.stringify([localStorage, sessionStorage]))).not.toContain(
    secret
  );
});
test('report download is scoped and labeled', async ({ page }) => {
  await page.goto('/reports?type=repositories&repo=payment-gateway');
  await page.getByText('Generate report').click();
  const download = page.waitForEvent('download');
  await page.getByText('Download JSON').click();
  expect((await download).suggestedFilename()).toMatch(/^ecoscan-repositories-.*json$/);
});
for (const width of [390, 768, 1440])
  signedOut('sign in form is reachable at ' + width, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await page.goto('/login');
    await expect(page.locator('#login-email')).toBeInViewport();
  });
