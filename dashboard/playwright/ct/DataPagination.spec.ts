import { expect, test } from '@playwright/experimental-ct-vue';
import DataPagination from '@/components/DataPagination.vue';

test.describe('DataPagination component', () => {
  test('emits page updates and disables boundary buttons appropriately', async ({ mount }) => {
    const emitted: number[] = [];
    const component = await mount(DataPagination, {
      props: {
        currentPage: 1,
        totalItems: 28,
        perPage: 10,
        'onUpdate:currentPage': (page: number) => emitted.push(page)
      }
    });

    await expect(component.getByTestId('pagination-info')).toHaveText('Showing 1–10 of 28');
    await expect(component.getByTestId('pagination-prev')).toBeDisabled();
    await expect(component.getByTestId('pagination-next')).toBeEnabled();

    await component.getByTestId('pagination-next').click();
    expect(emitted).toEqual([2]);

    await component.getByRole('button', { name: '3' }).click();
    expect(emitted).toEqual([2, 3]);
  });
});

test('announces empty results and disables all controls', async ({ mount }) => {
  const pagination = await mount(DataPagination, {
    props: { currentPage: 3, totalItems: 0, emptyLabel: 'No scans' }
  });
  const info = pagination.getByTestId('pagination-info');
  await expect(info).toHaveText('No scans');
  await expect(info).toHaveAttribute('aria-live', 'polite');
  await expect(pagination.locator('button:enabled')).toHaveCount(0);
});

test('clamps a stale page after filtering and supports the final partial page', async ({ mount }) => {
  const pagination = await mount(DataPagination, { props: { currentPage: 10, totalItems: 23 } });
  await expect(pagination.getByTestId('pagination-info')).toHaveText('Showing 21–23 of 23');
  await expect(pagination.locator('[aria-current="page"]')).toHaveText('3');
  await expect(pagination.getByTestId('pagination-next')).toBeDisabled();
  await expect(pagination.getByTestId('pagination-prev')).toBeEnabled();
});

test('keeps the controls compact for ten thousand repositories', async ({ mount }) => {
  const pagination = await mount(DataPagination, { props: { currentPage: 500, totalItems: 10000 } });
  await expect(pagination.getByTestId('pagination-info')).toHaveText('Showing 4991–5000 of 10000');
  await expect(pagination.getByRole('button', { name: '1000' })).toBeVisible();
  expect(await pagination.getByRole('button').count()).toBeLessThanOrEqual(11);
});
