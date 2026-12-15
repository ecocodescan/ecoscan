import { expect, test } from '@playwright/experimental-ct-vue';
import AppHeader from '@/components/AppHeader.vue';

test.describe('AppHeader component', () => {
  test('renders primary nav and light-orange Live with Mock Data badge immediately after Repositories', async ({
    mount
  }) => {
    const component = await mount(AppHeader, {
      props: { activeNav: 'repositories' }
    });

    const navLinks = component.locator('nav[aria-label="Primary Navigation"] a');
    await expect(navLinks).toHaveCount(4);
    await expect(navLinks.nth(0)).toHaveText('Overview');
    await expect(navLinks.nth(1)).toHaveText('Leaderboard');
    await expect(navLinks.nth(2)).toHaveText('Teams');
    await expect(navLinks.nth(3)).toHaveText('Repositories');
    await expect(navLinks.nth(3)).toHaveAttribute('aria-current', 'page');

    const navChildren = component.locator('nav[aria-label="Primary Navigation"] > *');
    await expect(navChildren).toHaveCount(5);
    await expect(navChildren.nth(3)).toHaveText('Repositories');
    await expect(navChildren.nth(4)).toHaveAttribute('data-testid', 'mock-live-badge');

    const badge = component.getByTestId('mock-live-badge');
    await expect(badge).toBeVisible();
    await expect(badge).toContainText('Live with Mock Data');

    const styles = await badge.evaluate((el) => {
      const cs = window.getComputedStyle(el);
      return { bg: cs.backgroundColor, color: cs.color };
    });
    expect(styles.bg).toBe('rgb(255, 234, 213)');
    expect(styles.color).toBe('rgb(154, 52, 18)');
  });

  test('opens user menu dropdown and closes on Escape', async ({ mount, page }) => {
    const component = await mount(AppHeader, {
      props: { activeNav: 'overview' }
    });

    const menuBtn = component.getByTestId('user-menu-btn');
    const dropdown = component.getByTestId('user-menu-dropdown');

    await expect(dropdown).toBeHidden();
    await menuBtn.click();
    await expect(dropdown).toBeVisible();
    await expect(menuBtn).toHaveAttribute('aria-expanded', 'true');

    await page.keyboard.press('Escape');
    await expect(dropdown).toBeHidden();
    await expect(menuBtn).toHaveAttribute('aria-expanded', 'false');
  });
});

test('keyboard navigation wraps, supports Home and End, and restores focus', async ({ mount, page }) => {
  const header = await mount(AppHeader);
  const trigger = header.getByTestId('user-menu-btn');
  const first = header.getByRole('menuitem', { name: 'Energy Methodology' });
  const last = header.getByRole('menuitem', { name: 'Sign Out' });
  await trigger.press('ArrowUp');
  await expect(last).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(first).toBeFocused();
  await page.keyboard.press('End');
  await expect(last).toBeFocused();
  await page.keyboard.press('Home');
  await expect(first).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(trigger).toBeFocused();
  await expect(header.getByRole('menu')).toBeHidden();
});
