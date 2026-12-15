import { expect, test } from '@playwright/experimental-ct-vue';
import MultiMetricTrendsChart from '@/components/MultiMetricTrendsChart.vue';
import type { MultiMetricTrends } from '@/types/telemetry';

const sampleTrends: MultiMetricTrends = {
  score: {
    wow: [81.2, 83.6, 86.1, 88.4],
    qtr: [76.4, 80.8, 84.9, 88.4],
    year: [54.2, 57.5, 60.8, 63.4, 66.9, 70.2, 73.5, 76.8, 79.4, 82.6, 85.8, 88.4]
  },
  energy: {
    wow: [4210, 4050, 3760, 3840],
    qtr: [4680, 4390, 4080, 3840],
    year: [5320, 5180, 4960, 4790, 4620, 4480, 4350, 4210, 4090, 3980, 3910, 3840]
  },
  co2: {
    wow: [15420, 14980, 14560, 14280],
    qtr: [17600, 16420, 15290, 14280],
    year: [21200, 20450, 19780, 19120, 18460, 17850, 17190, 16540, 15920, 15340, 14790, 14280]
  },
  sci: {
    wow: [1.58, 1.51, 1.46, 1.42],
    qtr: [1.84, 1.69, 1.54, 1.42],
    year: [2.46, 2.34, 2.22, 2.11, 1.98, 1.89, 1.79, 1.71, 1.63, 1.55, 1.48, 1.42]
  }
};

test.describe('MultiMetricTrendsChart component', () => {
  test('renders SVG chart, switches timeframes, and shows empty state when all metrics toggled off', async ({
    mount
  }) => {
    const component = await mount(MultiMetricTrendsChart, {
      props: { trends: sampleTrends }
    });

    await expect(component.getByTestId('stock-chart-svg')).toBeVisible();
    await expect(component.getByTestId('chart-tooltip')).toContainText('Week 4');
    await expect(component.getByTestId('chart-tooltip')).toContainText('88.4');

    await component.getByRole('tab', { name: 'Quarter (MoM)' }).click();
    await expect(component.getByTestId('chart-tooltip')).toContainText('Dec');

    await component.getByRole('tab', { name: 'Full Year (MoM)' }).click();
    await expect(component.getByTestId('stock-chart-svg')).toContainText('Jan');

    for (const metric of ['score', 'energy', 'co2', 'sci']) {
      await component.locator(`button[data-metric="${metric}"]`).click();
    }

    await expect(component.getByTestId('trends-empty')).toBeVisible();
    await expect(component.getByTestId('stock-chart-svg')).toBeHidden();

    await component.locator('button[data-metric="score"]').click();
    await expect(component.getByTestId('stock-chart-svg')).toBeVisible();
  });
});
