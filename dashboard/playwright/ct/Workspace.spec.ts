import { test, expect } from '@playwright/experimental-ct-vue';
import CursorButtons from '../../src/components/CursorButtons.vue';
import QueryState from '../../src/components/QueryState.vue';
import Scenario from '../../src/features/impact/Scenario.vue';

test('paging respects both boundaries', async ({ mount }) => {
  const controls = await mount(CursorButtons, { props: { previous: false, next: 17 } });
  await expect(controls.getByText('Previous')).toBeDisabled();
  await expect(controls.getByText('Next')).toBeEnabled();
});
test('announces an empty query separately from loading', async ({ mount }) => {
  const state = await mount(QueryState, { props: { busy: false, empty: true } });
  await expect(state).toHaveText('No matching records.');
});
test('compares scenario inputs without persisting a sample', async ({ mount }) => {
  const form = await mount(Scenario, { props: { repo: 'demo/service' } });
  await form.getByRole('button', { name: 'Compare scenarios' }).click();
  await expect(form.locator('output')).toContainText('Change -16.000');
});
