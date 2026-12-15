import { expect, test } from '@playwright/experimental-ct-vue';
import ScanCoverage from '@/components/ScanCoverage.vue';

test('announces empty coverage without reporting a zero score', async ({ mount }) => {
  const panel = await mount(ScanCoverage, { props: { coverage: { total: 0, scanned: 0, unscanned: 0, coveragePercentage: null } } });
  await expect(panel).toContainText('No tracked repositories yet');
  await expect(panel.getByRole('progressbar')).toHaveCount(0);
});
test('reports the count awaiting a default branch scan', async ({ mount }) => {
  const panel = await mount(ScanCoverage, { props: { coverage: { total: 4, scanned: 3, unscanned: 1, coveragePercentage: 75 } } });
  await expect(panel).toContainText('75.0%');
  await expect(panel).toContainText('1 awaiting a scan');
  await expect(panel.getByRole('progressbar')).toHaveAttribute('value', '3');
});
