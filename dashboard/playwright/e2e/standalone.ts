import { test as base, expect, type Page } from '@playwright/test';

export async function signIn(page: Page) {
  await page.locator('#login-email').fill('admin');
  await page.locator('#login-password').fill('password');
  await page.getByRole('button', { name: 'Sign In', exact: true }).click();
}

// Exercise the real login once per test so subsequent navigations share the tab session.
export const test = base.extend({
  page: async ({ page }, use) => {
    await page.goto('/login');
    await signIn(page);
    await expect(page).toHaveURL(/\/$/);
    await use(page);
  }
});
export { expect };
