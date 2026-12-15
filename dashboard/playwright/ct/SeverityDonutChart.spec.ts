import { expect, test } from '@playwright/experimental-ct-vue';
import SeverityDonutChart from '@/components/SeverityDonutChart.vue';

test.describe('SeverityDonutChart component', () => {
  test('displays center issue count and all severity breakdown rows', async ({ mount }) => {
    const component = await mount(SeverityDonutChart, {
      props: {
        severity: { critical: 2, high: 8, medium: 15, low: 5, total: 30 },
        subtitle: '30 open findings across 3 repos'
      }
    });

    await expect(component.locator('svg')).toContainText('30');
    await expect(component).toContainText('CRITICAL');
    await expect(component).toContainText('2 · 6.7%');
    await expect(component).toContainText('HIGH');
    await expect(component).toContainText('8 · 26.7%');
    await expect(component).toContainText('MEDIUM');
    await expect(component).toContainText('15 · 50.0%');
    await expect(component).toContainText('LOW');
    await expect(component).toContainText('5 · 16.7%');
  });
});
