<script setup lang="ts">
import { getEnvConfig } from '@/config/env';
const demo = getEnvConfig().dataMode === 'mock';
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import type { KpiTrendSlide, MultiMetricTrends } from '@/types/telemetry';

const props = withDefaults(
  defineProps<{
    title: string;
    value: string;
    unit?: string;
    badge?: string;
    badgeTone?: 'success' | 'info' | 'warning' | 'error';
    iconBgTone?: 'success' | 'info' | 'warning' | 'error';
    valueTone?: 'primary' | 'default' | 'warning';
    trends: KpiTrendSlide[];
    history?: MultiMetricTrends;
    metric?: 'score' | 'energy' | 'co2' | 'sci';
    rotationMs?: number;
  }>(),
  {
    unit: '',
    badge: '',
    badgeTone: 'success',
    iconBgTone: 'success',
    valueTone: 'default',
    rotationMs: 5000
  }
);

const currentSlideIdx = ref(0);
const isTurning = ref(false);
let intervalHandle: ReturnType<typeof setInterval> | null = null;
let timeoutHandle: ReturnType<typeof setTimeout> | null = null;

const activeSlide = computed<KpiTrendSlide>(() => {
  const slide = props.trends[currentSlideIdx.value] ??
    props.trends[0] ?? { label: 'Month Trend', value: '0%', positive: true };
  if (demo) return slide;
  const label = slide.label;
  const missing = { label, value: '—', positive: true };
  const dates = props.history?.dates;
  if (!props.metric || !dates?.length || !props.history) return missing;
  const series = props.history[props.metric].year;
  const current = series.at(-1);
  const days = label === '10D Trend' ? 10 : label === 'Quarter Trend' ? 90 : 30;
  const cutoff = Date.parse(dates[dates.length - 1]!) - days * 86400000;
  let index = dates.length - 2;
  while (index >= 0 && Date.parse(dates[index]!) > cutoff) index--;
  const previous = series[index];
  if (previous == null || current == null || !previous) return missing;
  const change = (current - previous) / previous * 100;
  const direction = change > 0 ? '▲ +' : change < 0 ? '▼ ' : '';
  return { label, value: direction + change.toFixed(1) + '%', positive: change >= 0 };
});

function toneClass(tone: 'success' | 'info' | 'warning' | 'error'): string {
  switch (tone) {
    case 'info':
      return 'bg-info-container text-on-info-container';
    case 'warning':
      return 'bg-warning-container text-on-warning-container';
    case 'error':
      return 'bg-light-error-container text-light-on-error-container';
    default:
      return 'bg-success-container text-on-success-container';
  }
}

onMounted(() => {
  if (typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches) return;
  if ((!demo && !props.history?.dates?.length) || props.trends.length <= 1 || props.rotationMs <= 0) return;
  const prefersReduced =
    typeof window !== 'undefined' &&
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  if (prefersReduced) return;

  intervalHandle = setInterval(() => {
    isTurning.value = true;
    timeoutHandle = setTimeout(() => {
      currentSlideIdx.value = (currentSlideIdx.value + 1) % props.trends.length;
      isTurning.value = false;
    }, 260);
  }, props.rotationMs);
});

onBeforeUnmount(() => {
  if (intervalHandle) clearInterval(intervalHandle);
  if (timeoutHandle) clearTimeout(timeoutHandle);
});
</script>

<template>
  <article
    data-component-id="card-elevated"
    data-component-type="card"
    data-component-variant="elevated"
    class="group h-full bg-light-surface-container-lowest border border-light-outline-variant rounded-md p-gutter-md shadow-sm flex flex-col justify-between gap-gutter-sm transition-transform duration-state-change ease-state-change hover:scale-[1.03] hover:shadow-md hover:border-light-primary"
  >
    <header class="flex items-center justify-between gap-gutter-xs">
      <h2 class="font-headline text-body-md font-bold text-light-on-surface truncate">
        {{ title }}
      </h2>
      <span
        class="w-9 h-9 rounded-full flex items-center justify-center shrink-0 transition-transform duration-state-change group-hover:scale-110"
        :class="toneClass(iconBgTone)"
        aria-hidden="true"
      >
        <slot name="icon" />
      </span>
    </header>

    <div class="min-h-[36px] flex flex-wrap items-center justify-between gap-gutter-xs">
      <div class="flex items-baseline gap-1 min-w-0" :class="{ 'w-full justify-between': !badge }">
        <span
          class="font-headline text-headline-lg tabular-nums metric-value"
          :class="
            valueTone === 'primary'
              ? 'text-light-primary'
              : valueTone === 'warning'
                ? 'text-warning'
                : 'text-light-on-surface'
          "
        >
          {{ value }}
        </span>
        <span v-if="unit" class="font-body text-body-sm text-light-on-surface-variant whitespace-nowrap">
          {{ unit }}
        </span>
      </div>
      <span
        v-if="badge"
        class="px-2 py-0.5 rounded-full font-label text-label-sm font-bold whitespace-nowrap metric-badge"
        :class="toneClass(badgeTone)"
      >
        {{ badge }}
      </span>
    </div>

    <div
      class="pt-gutter-xs border-t border-light-outline-variant flex items-center justify-between gap-gutter-xs"
      :class="{ 'kpi-turning': isTurning }"
      data-testid="kpi-trend-footer"
    >
      <span class="font-label text-label-sm font-bold text-light-on-surface-variant">
        {{ activeSlide.label }}
      </span>
      <span
        class="inline-flex items-center gap-0.5 font-mono text-mono-sm font-bold tabular-nums"
        :class="activeSlide.positive ? 'text-success' : 'text-light-error'"
      >
        {{ activeSlide.value }}
      </span>
    </div>
  </article>
</template>
