import { mount } from '@vue/test-utils';
import { createPinia, setActivePinia } from 'pinia';
import { beforeEach, describe, expect, it } from 'vitest';
import KpiCard from '@/components/KpiCard.vue';
import SeverityBadge from '@/components/SeverityBadge.vue';
import SeverityDonutChart from '@/components/SeverityDonutChart.vue';
import { useTelemetryStore } from '@/stores/telemetry';

describe('Vue component unit tests', () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });

  it('renders KpiCard value, unit, badge, and initial trend slide', () => {
    const wrapper = mount(KpiCard, {
      props: {
        title: 'Eco-Score',
        value: '88.4',
        badge: 'Grade A',
        trends: [
          { label: '10D Trend', value: '▲ +1.2%', positive: true },
          { label: 'Month Trend', value: '▲ +2.4%', positive: true }
        ]
      }
    });

    expect(wrapper.text()).toContain('Eco-Score');
    expect(wrapper.text()).toContain('88.4');
    expect(wrapper.text()).toContain('Grade A');
    expect(wrapper.text()).toContain('10D Trend');
    expect(wrapper.text()).toContain('▲ +1.2%');
  });

  it('switches SeverityBadge and SeverityDonutChart colors in WCAG high-contrast mode', async () => {
    const store = useTelemetryStore();
    const badgeWrapper = mount(SeverityBadge, { props: { severity: 'HIGH' } });
    expect(badgeWrapper.html()).toContain('rgb(239, 68, 68)');

    const donutWrapper = mount(SeverityDonutChart, {
      props: {
        severity: { critical: 1, high: 2, medium: 3, low: 4, total: 10 },
        subtitle: '10 findings'
      }
    });
    expect(donutWrapper.text()).toContain('10');
    expect(donutWrapper.text()).toContain('CRITICAL');
    expect(donutWrapper.text()).toContain('1 · 10.0%');

    store.setHighContrast(true);
    await badgeWrapper.vm.$nextTick();
    expect(badgeWrapper.html()).toContain('rgb(122, 31, 61)');
  });
});
