import { mount } from '@vue/test-utils';
import { createMemoryHistory, createRouter } from 'vue-router';
import { expect, it, vi } from 'vitest';
import meta from '@/data/ruleMetadata.json';
import Catalog from '@/features/governance/Catalog.vue';
import RegisterView from '@/views/RegisterView.vue';
import SignInView from '@/views/SignInView.vue';

vi.mock('@/stores/telemetry', () => ({ useTelemetryStore: () => ({ dataMode: 'api' }) }));

function options() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/:pathMatch(.*)*', component: Catalog }]
  });
  return { global: { plugins: [router] } };
}

it('uses the Stitch rule and language labels at sign-in and registration', () => {
  for (const view of [RegisterView, SignInView]) {
    const page = mount(view, options());
    expect(page.get('aside').text()).toMatch(/246\s*Built-in Green Rules\s*22\s*Languages & IaC/);
    page.unmount();
  }
});

it('shows the catalog totals and each advisory with its source and examples', async () => {
  const page = mount(Catalog, options());
  expect(page.text()).toContain(`${meta.entries} catalog entries · ${meta.ids} distinct IDs`);
  for (const id of ['ES-HTML-01', 'ES-JS-06', 'ES-PY-21', 'ES-PY-22', 'ES-PY-23']) {
    await page.get('input[type="search"]').setValue(id);
    expect(page.findAll('details')).toHaveLength(1);
    const rule = page.get('details');
    expect(rule.get('summary').text()).toContain(id);
    expect(rule.text()).toContain('advisory');
    expect(rule.get('a[href^="https://"]').text()).toContain(id);
    expect(rule.findAll('pre')).toHaveLength(2);
  }
  page.unmount();
});
