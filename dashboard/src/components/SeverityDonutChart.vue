<script setup lang="ts">
import { computed } from 'vue';
import { useTelemetryStore } from '@/stores/telemetry';
import type { SeverityBreakdown, SeverityLevel } from '@/types/telemetry';
import { computeSeverityPercentages } from '@/utils/calculations';

const props = withDefaults(
  defineProps<{
    severity: SeverityBreakdown;
    subtitle?: string;
  }>(),
  {
    subtitle: 'Open sustainability findings distribution'
  }
);

const store = useTelemetryStore();

const CIRCUMFERENCE = 2 * Math.PI * 56; // 351.858

const palette = computed<Record<SeverityLevel, string>>(() =>
  store.highContrast
    ? {
        CRITICAL: '#7F1D1D',
        HIGH: '#7A1F3D',
        MEDIUM: '#6B3A00',
        LOW: '#004488'
      }
    : {
        CRITICAL: '#7F1D1D',
        HIGH: '#EF4444',
        MEDIUM: '#F97316',
        LOW: '#FACC15'
      }
);

const pcts = computed(() => computeSeverityPercentages(props.severity));

const segments = computed(() => {
  const total = Math.max(1, props.severity.total);
  const items: Array<{ level: SeverityLevel; count: number; pct: string; color: string }> = [
    { level: 'CRITICAL', count: props.severity.critical, pct: pcts.value.criticalPct, color: palette.value.CRITICAL },
    { level: 'HIGH', count: props.severity.high, pct: pcts.value.highPct, color: palette.value.HIGH },
    { level: 'MEDIUM', count: props.severity.medium, pct: pcts.value.mediumPct, color: palette.value.MEDIUM },
    { level: 'LOW', count: props.severity.low, pct: pcts.value.lowPct, color: palette.value.LOW }
  ];

  let offset = 0;
  return items.map((item) => {
    const len = props.severity.total > 0 ? (item.count / total) * CIRCUMFERENCE : 0;
    const dashOffset = -offset;
    offset += len;
    return {
      ...item,
      dashArray: `${len.toFixed(1)} ${CIRCUMFERENCE.toFixed(2)}`,
      dashOffset: dashOffset.toFixed(1)
    };
  });
});

const srSummary = computed(
  () =>
    `Severity Breakdown Summary: ${props.severity.critical} Critical (${pcts.value.criticalPct}), ${props.severity.high} High (${pcts.value.highPct}), ${props.severity.medium} Medium (${pcts.value.mediumPct}), ${props.severity.low} Low (${pcts.value.lowPct}).`
);
</script>

<template>
  <article
    class="h-full bg-light-surface-container-lowest border border-light-outline-variant rounded-md p-gutter-lg shadow-sm flex flex-col justify-between gap-gutter-md"
  >
    <header class="flex items-center justify-between">
      <div>
        <h2 class="font-headline text-headline-md text-light-on-surface" data-design-text-token="headline-md">
          Severity Breakdown
        </h2>
        <p class="font-body text-body-sm text-light-on-surface-variant" data-design-text-token="body-sm">
          {{ subtitle }}
        </p>
      </div>
    </header>

    <div class="grid grid-cols-12 items-center gap-gutter-md">
      <div class="col-span-5 flex justify-center">
        <svg
          viewBox="0 0 160 160"
          class="w-40 h-40"
          role="img"
          aria-label="Severity distribution pie chart"
          aria-describedby="sr-severity-summary"
        >
          <circle cx="80" cy="80" r="56" fill="none" stroke="#ECEFE9" stroke-width="28" />
          <template v-for="seg in segments" :key="seg.level">
            <circle
              v-if="seg.count > 0"
              cx="80"
              cy="80"
              r="56"
              fill="none"
              :stroke="seg.color"
              stroke-width="28"
              :stroke-dasharray="seg.dashArray"
              :stroke-dashoffset="seg.dashOffset"
              transform="rotate(-90 80 80)"
            />
          </template>
          <text
            x="80"
            y="76"
            text-anchor="middle"
            fill="#191C19"
            font-size="22"
            font-weight="700"
            font-family="Wix Madefor Display"
          >
            {{ severity.total }}
          </text>
          <text
            x="80"
            y="94"
            text-anchor="middle"
            fill="#404942"
            font-size="11"
            font-family="Instrument Sans"
          >
            Issues
          </text>
        </svg>
      </div>

      <div id="sr-severity-summary" class="sr-only">
        <p>{{ srSummary }}</p>
      </div>

      <div class="col-span-7 flex flex-col gap-gutter-sm">
        <div
          v-for="seg in segments"
          :key="`legend-${seg.level}`"
          class="flex items-center justify-between px-gutter-sm py-gutter-xs rounded bg-light-surface-container-low"
        >
          <div class="flex items-center gap-gutter-sm">
            <span
              class="w-3 h-3 rounded-full shrink-0"
              :style="{ backgroundColor: seg.color }"
              aria-hidden="true"
            />
            <span class="font-label text-label-sm font-bold text-light-on-surface">
              {{ seg.level }}
            </span>
          </div>
          <span class="font-mono text-mono-sm font-bold text-light-on-surface tabular-nums">
            {{ seg.count }} · {{ seg.pct }}
          </span>
        </div>
      </div>
    </div>
  </article>
</template>
