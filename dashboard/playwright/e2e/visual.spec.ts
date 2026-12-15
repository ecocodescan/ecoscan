import { test, expect } from '@playwright/test';
for (const width of [390, 768, 1440]) {
  for (const path of [
    '/',
    '/repositories',
    '/findings',
    '/scans',
    '/sustainability',
    '/governance',
    '/reports'
  ]) {
    for (const contrast of [false, true]) {
      test(path + ' ' + width + ' contrast ' + contrast, async ({ page }) => {
        await page.setViewportSize({ width, height: 900 });
        await page.emulateMedia({ reducedMotion: 'reduce' });
        await page.addInitScript(
          (active) => localStorage.setItem('ecoscan.a11yHighContrast', String(active)),
          contrast
        );
        await page.goto(path);
        await page.evaluate(() => document.fonts.ready);
        await expect(page).toHaveScreenshot({ animations: 'disabled', maxDiffPixelRatio: 0.005 });
      });
    }
  }
}
