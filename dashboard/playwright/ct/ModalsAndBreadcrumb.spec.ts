import { expect, test } from '@playwright/experimental-ct-vue';
import BreadcrumbBar from '@/components/BreadcrumbBar.vue';
import TopOffendingFilesModal from '@/components/TopOffendingFilesModal.vue';

test.describe('BreadcrumbBar and Modal components', () => {
  test('toggles accessibility switch state in BreadcrumbBar', async ({ mount }) => {
    const component = await mount(BreadcrumbBar, {
      props: {
        items: [{ label: 'Overview', to: '/' }, { label: 'Teams' }]
      }
    });

    const toggle = component.getByTestId('a11y-toggle');
    await expect(toggle).toHaveAttribute('aria-checked', 'false');
    await expect(toggle).toContainText('Accessibility: OFF');

    await toggle.click();
    await expect(toggle).toHaveAttribute('aria-checked', 'true');
    await expect(toggle).toContainText('Accessibility: ON');
  });

  test('renders TopOffendingFilesModal dialog with pagination and close event', async ({ mount }) => {
    let closed = false;
    const files = Array.from({ length: 7 }, (_, i) => ({
      filePath: `src/service/file_${i + 1}.rs`,
      issues: 6 - Math.min(4, i),
      energyWasteKwh: 14 - i,
      co2ImpactKg: 7 - i * 0.5,
      topSeverity: i < 2 ? ('HIGH' as const) : ('MEDIUM' as const)
    }));

    const component = await mount(TopOffendingFilesModal, {
      props: {
        open: true,
        repoName: 'acme/payment-gateway',
        files,
        onClose: () => {
          closed = true;
        }
      }
    });

    await expect(component.getByRole('dialog')).toBeVisible();
    await expect(component).toContainText('src/service/file_1.rs');
    await expect(component.getByTestId('pagination-info')).toHaveText('Showing 1–5 of 7');

    await component.getByTestId('pagination-next').click();
    await expect(component).toContainText('src/service/file_6.rs');

    await component.getByRole('button', { name: 'Close dialog' }).click();
    expect(closed).toBe(true);
  });
});
