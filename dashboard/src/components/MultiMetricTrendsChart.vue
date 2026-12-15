<script setup lang="ts">
import { computed, ref } from 'vue';
import type { MultiMetricTrends, TimeframeKey, TrendMetricKey } from '@/types/telemetry';
import { computeEcoGrade } from '@/utils/calculations';

const props = withDefaults(
  defineProps<{
    trends: MultiMetricTrends;
    title?: string;
    subtitle?: string;
    ariaLabel?: string;
  }>(),
  {
    title: 'Sustainability & Carbon Market Trends',
    subtitle:
      'Compare normalized trajectories across Eco-Score, Energy & Cost, CO2 Emissions, and SCI over Week-on-Week, Quarter, and Full-Year periods.',
    ariaLabel: 'Sustainability Market Trends'
  }
);

const METRIC_ORDER: TrendMetricKey[] = ['score', 'energy', 'co2', 'sci'];

const TF_LABELS: Record<TimeframeKey, string[]> = {
  wow: ['Week 1', 'Week 2', 'Week 3', 'Week 4'],
  qtr: ['Sep', 'Oct', 'Nov', 'Dec'],
  year: ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']
};

const TF_TABS: Array<{ key: TimeframeKey; label: string }> = [
  { key: 'wow', label: 'Week on Week' },
  { key: 'qtr', label: 'Quarter (MoM)' },
  { key: 'year', label: 'Full Year (MoM)' }
];

const selectedMetrics = ref<Set<TrendMetricKey>>(new Set(['score', 'energy', 'co2', 'sci']));
const activeTf = ref<TimeframeKey>('wow');
const hoveredPeriodIdx = ref<number | null>(null);
const tooltipClientPos = ref<{ x: number; y: number } | null>(null);
const wrapRef = ref<HTMLElement | null>(null);

const W = 1160;
const H = 340;
const PAD_L = 104;
const PAD_R = 104;
const PAD_T = 32;
const PAD_B = 38;
const PLOT_W = W - PAD_L - PAD_R;
const PLOT_H = H - PAD_T - PAD_B;

const AXIS_POSITIONS: Record<
  TrendMetricKey,
  { lineX: number; x: number; anchor: 'start' | 'end'; titleX: number }
> = {
  score: { lineX: 10, x: 46, anchor: 'end', titleX: 46 },
  energy: { lineX: 56, x: 100, anchor: 'end', titleX: 100 },
  co2: { lineX: W - 102, x: W - 96, anchor: 'start', titleX: W - 96 },
  sci: { lineX: W - 52, x: W - 46, anchor: 'start', titleX: W - 46 }
};

interface SeriesConfig {
  key: TrendMetricKey;
  label: string;
  axisTitle: string;
  min: number;
  max: number;
  dotColor: string;
  lineStart: string;
  lineEnd: string;
  barTop: string;
  barBottom: string;
  activeClass: string;
  dotBgClass: string;
  formatTick: (v: number) => string;
  formatVal: (v: number) => string;
}

const seriesConfigs = computed<Record<TrendMetricKey, SeriesConfig>>(() => {
  const computeBounds = (vals: number[], padPct: number, floorZero = true) => {
    if (!vals.length) return { min: 0, max: 1 };
    const rawMin = Math.min(...vals);
    const rawMax = Math.max(...vals);
    const span = Math.max(rawMax - rawMin, rawMax * 0.2, 1);
    const min = floorZero ? Math.max(0, rawMin - span * padPct) : rawMin - span * padPct;
    const max = rawMax + span * padPct;
    return { min, max };
  };

  const scoreBounds = { min: 40, max: 100 };
  const energyVals = [...props.trends.energy.wow, ...props.trends.energy.qtr, ...props.trends.energy.year];
  const co2Vals = [...props.trends.co2.wow, ...props.trends.co2.qtr, ...props.trends.co2.year];
  const sciVals = [...props.trends.sci.wow, ...props.trends.sci.qtr, ...props.trends.sci.year];

  const energyBounds = computeBounds(energyVals, 0.25);
  const co2Bounds = computeBounds(co2Vals, 0.25);
  const sciBounds = computeBounds(sciVals, 0.25);

  return {
    score: {
      key: 'score',
      label: 'Eco-Score',
      axisTitle: 'Score',
      min: scoreBounds.min,
      max: scoreBounds.max,
      dotColor: '#003B5E',
      lineStart: '#002842',
      lineEnd: '#005A8D',
      barTop: 'rgba(207, 232, 255, 0.72)',
      barBottom: 'rgba(207, 232, 255, 0.14)',
      activeClass: 'border-info bg-info-container text-on-info-container',
      dotBgClass: 'bg-info',
      formatTick: (v) => `${Math.round(v)}`,
      formatVal: (v) => `${v.toFixed(1)} (${computeEcoGrade(v)})`
    },
    energy: {
      key: 'energy',
      label: 'Energy & Cost',
      axisTitle: 'kWh',
      min: energyBounds.min,
      max: energyBounds.max,
      dotColor: '#8C0009',
      lineStart: '#690005',
      lineEnd: '#BA1A1A',
      barTop: 'rgba(255, 218, 214, 0.78)',
      barBottom: 'rgba(255, 218, 214, 0.16)',
      activeClass: 'border-light-error bg-light-error-container text-light-on-error-container',
      dotBgClass: 'bg-light-error',
      formatTick: (v) => (v >= 1000 ? `${(v / 1000).toFixed(1)}k` : `${Math.round(v)}`),
      formatVal: (v) => `${Math.round(v).toLocaleString('en-US')} kWh · $${Math.round(v * 0.13)}`
    },
    co2: {
      key: 'co2',
      label: 'CO2 Emissions',
      axisTitle: 'kg CO2',
      min: co2Bounds.min,
      max: co2Bounds.max,
      dotColor: '#00331B',
      lineStart: '#002110',
      lineEnd: '#004526',
      barTop: 'rgba(200, 243, 206, 0.78)',
      barBottom: 'rgba(200, 243, 206, 0.16)',
      activeClass: 'border-light-primary bg-success-container text-on-success-container',
      dotBgClass: 'bg-light-primary',
      formatTick: (v) => (v >= 1000 ? `${(v / 1000).toFixed(1)}k` : `${Math.round(v)}`),
      formatVal: (v) => `${v.toLocaleString('en-US', { maximumFractionDigits: 1 })} kg`
    },
    sci: {
      key: 'sci',
      label: 'SCI',
      axisTitle: 'SCI',
      min: sciBounds.min,
      max: sciBounds.max,
      dotColor: '#5C3100',
      lineStart: '#452400',
      lineEnd: '#8F4E00',
      barTop: 'rgba(255, 220, 190, 0.78)',
      barBottom: 'rgba(255, 220, 190, 0.16)',
      activeClass: 'border-warning bg-warning-container text-on-warning-container',
      dotBgClass: 'bg-warning',
      formatTick: (v) => v.toFixed(1),
      formatVal: (v) => `${v.toFixed(2)} g/1k`
    }
  };
});

const activeKeys = computed(() => METRIC_ORDER.filter((k) => selectedMetrics.value.has(k)));
const labels = computed(() => {
  const length = props.trends.score[activeTf.value].length;
  if (!length) return [];
  return props.trends.dates?.length ? props.trends.dates.slice(-length) : TF_LABELS[activeTf.value];
});
const stepX = computed(() => PLOT_W / Math.max(1, labels.value.length));
const activePeriodIdx = computed(() => {
  const maxIdx = Math.max(0, labels.value.length - 1);
  if (hoveredPeriodIdx.value === null) return maxIdx;
  return Math.max(0, Math.min(maxIdx, hoveredPeriodIdx.value));
});

function toggleMetric(metric: TrendMetricKey) {
  const next = new Set(selectedMetrics.value);
  if (next.has(metric)) next.delete(metric);
  else next.add(metric);
  selectedMetrics.value = next;
}

function selectTimeframe(tf: TimeframeKey) {
  activeTf.value = tf;
  hoveredPeriodIdx.value = null;
  tooltipClientPos.value = null;
}

function handleTabKeydown(event: KeyboardEvent, currentIdx: number) {
  if (event.key !== 'ArrowRight' && event.key !== 'ArrowLeft') return;
  event.preventDefault();
  const nextIdx =
    event.key === 'ArrowRight'
      ? (currentIdx + 1) % TF_TABS.length
      : (currentIdx - 1 + TF_TABS.length) % TF_TABS.length;
  const tab = TF_TABS[nextIdx];
  if (tab) selectTimeframe(tab.key);
}

function onPeriodHover(idx: number, event?: MouseEvent) {
  hoveredPeriodIdx.value = idx;
  if (event) {
    tooltipClientPos.value = { x: event.clientX, y: event.clientY };
  }
}

function onChartLeave() {
  hoveredPeriodIdx.value = null;
  tooltipClientPos.value = null;
}

const barGeometry = computed(() => {
  const n = labels.value.length;
  const barCount = Math.max(1, activeKeys.value.length);
  const groupW = Math.min(72, stepX.value * 0.62);
  const gap = 4;
  const singleBarW = Math.max(8, (groupW - gap * (barCount - 1)) / barCount);
  const bars: Array<{
    key: string;
    metric: TrendMetricKey;
    x: number;
    y: number;
    width: number;
    height: number;
  }> = [];

  for (let i = 0; i < n; i++) {
    const cx = PAD_L + stepX.value * i + stepX.value / 2;
    const startX = cx - (singleBarW * barCount + gap * (barCount - 1)) / 2;
    activeKeys.value.forEach((m, bIdx) => {
      const cfg = seriesConfigs.value[m];
      const val = props.trends[m][activeTf.value][i] ?? cfg.min;
      const denom = Math.max(0.0001, cfg.max - cfg.min);
      const norm = Math.max(0.06, Math.min(1, (val - cfg.min) / denom));
      const barH = norm * (PLOT_H * 0.78);
      bars.push({
        key: `${m}-${i}`,
        metric: m,
        x: startX + bIdx * (singleBarW + gap),
        y: PAD_T + PLOT_H - barH,
        width: singleBarW,
        height: barH
      });
    });
  }
  return bars;
});

const lineGeometry = computed(() => {
  return activeKeys.value.map((m) => {
    const cfg = seriesConfigs.value[m];
    const vals = props.trends[m][activeTf.value];
    const denom = Math.max(0.0001, cfg.max - cfg.min);
    const points = vals.map((v, i) => {
      const cx = PAD_L + stepX.value * i + stepX.value / 2;
      const norm = Math.max(0, Math.min(1, (v - cfg.min) / denom));
      const py = PAD_T + PLOT_H - norm * PLOT_H;
      return { x: cx, y: py };
    });
    return {
      metric: m,
      dotColor: cfg.dotColor,
      pointsAttr: points.map((p) => `${p.x},${p.y}`).join(' '),
      points
    };
  });
});

const guideX = computed(() => PAD_L + stepX.value * activePeriodIdx.value + stepX.value / 2);

const tooltipStyle = computed(() => {
  const wrap = wrapRef.value;
  if (tooltipClientPos.value && wrap) {
    const rect = wrap.getBoundingClientRect();
    const tipW = 225;
    const tipH = 128;
    let left = tooltipClientPos.value.x - rect.left + 16;
    if (left + tipW > rect.width - 108) {
      left = Math.max(12, tooltipClientPos.value.x - rect.left - tipW - 16);
    }
    const top = Math.max(12, Math.min(Math.max(12, rect.height - tipH - 28), tooltipClientPos.value.y - rect.top - tipH / 2));
    return { left: `${left}px`, top: `${top}px` };
  }
  const pct = (guideX.value / W) * 100;
  return pct > 62
    ? { right: '118px', top: '18px' }
    : { left: `${Math.max(12, pct)}%`, top: '18px' };
});

const srSummaryText = computed(() => {
  const tfText = TF_TABS.find((t) => t.key === activeTf.value)?.label ?? 'Period';
  const parts = activeKeys.value.map((m) => {
    const vals = props.trends[m][activeTf.value];
    const first = vals[0] ?? 0;
    const last = vals[vals.length - 1] ?? 0;
    const cfg = seriesConfigs.value[m];
    return `${cfg.label}: ${cfg.formatVal(first)} to ${cfg.formatVal(last)}`;
  });
  return `${tfText} trajectory: ${parts.join('; ')}.`;
});
</script>

<template>
  <section
    :aria-label="ariaLabel"
    class="bg-light-surface-container-lowest border border-light-outline-variant rounded-md p-gutter-lg shadow-sm flex flex-col gap-gutter-md"
  >
    <header>
      <h2 class="font-headline text-headline-md text-light-on-surface" data-design-text-token="headline-md">
        {{ title }}
      </h2>
      <p class="font-body text-body-sm text-light-on-surface-variant" data-design-text-token="body-sm">
        {{ subtitle }}
      </p>
    </header>

    <div
      class="flex flex-wrap items-center justify-between gap-gutter-sm pb-gutter-sm border-b border-light-outline-variant"
    >
      <div class="flex flex-wrap items-center gap-gutter-sm">
        <button
          v-for="m in METRIC_ORDER"
          :key="m"
          type="button"
          :data-metric="m"
          :aria-pressed="selectedMetrics.has(m)"
          class="inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded border font-label text-label-sm transition-colors duration-state-change"
          :class="
            selectedMetrics.has(m)
              ? seriesConfigs[m].activeClass
              : 'border-light-outline-variant bg-light-surface-container-lowest text-light-on-surface-variant opacity-60'
          "
          @click="toggleMetric(m)"
        >
          <span
            class="w-2.5 h-2.5 rounded-full"
            :class="seriesConfigs[m].dotBgClass"
            aria-hidden="true"
          />
          <span>{{ seriesConfigs[m].label }}</span>
        </button>
      </div>

      <div
        class="flex items-center gap-gutter-xs bg-light-surface-container-low p-1 rounded border border-light-outline-variant"
        role="tablist"
        aria-label="Select Timeframe"
      >
        <button
          v-for="(tab, idx) in TF_TABS"
          :key="tab.key"
          type="button"
          role="tab"
          :data-tf="tab.key"
          :aria-selected="activeTf === tab.key"
          class="px-gutter-sm py-1 rounded font-label text-label-sm transition-colors duration-state-change"
          :class="
            activeTf === tab.key
              ? 'bg-light-primary text-light-on-primary'
              : 'text-light-on-surface-variant hover:bg-light-surface-container'
          "
          @click="selectTimeframe(tab.key)"
          @keydown="handleTabKeydown($event, idx)"
        >
          {{ trends.dates ? { wow: '7 days', qtr: '90 days', year: '365 days' }[tab.key] : tab.label }}
        </button>
      </div>
    </div>

    <p v-if="labels.length < 2" role="status">
      {{ labels.length ? 'One observation on ' + labels[0] + '. Trends need scans on two different UTC dates.' : 'No scans recorded in this period.' }}
    </p>
    <div v-else-if="activeKeys.length > 0" ref="wrapRef" data-testid="trends-chart-wrap" class="relative">
      <div id="sr-trends-summary" class="sr-only">
        <h3>Screen Reader Data Summary for Trends Chart</h3>
        <p>{{ srSummaryText }}</p>
      </div>

      <svg
        data-testid="stock-chart-svg"
        :viewBox="`0 0 ${W} ${H}`"
        class="w-full h-80"
        role="img"
        aria-label="Multi-metric sustainability trend chart"
        aria-describedby="sr-trends-summary"
        @mouseleave="onChartLeave"
      >
        <defs>
          <template v-for="m in METRIC_ORDER" :key="`defs-${m}`">
            <linearGradient :id="`grad-bar-${m}`" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" :stop-color="seriesConfigs[m].barTop" />
              <stop offset="100%" :stop-color="seriesConfigs[m].barBottom" />
            </linearGradient>
            <linearGradient :id="`grad-line-${m}`" x1="0" y1="0" x2="1" y2="0">
              <stop offset="0%" :stop-color="seriesConfigs[m].lineStart" />
              <stop offset="100%" :stop-color="seriesConfigs[m].lineEnd" />
            </linearGradient>
          </template>
        </defs>

        <!-- Horizontal Grid Lines -->
        <line
          v-for="i in 5"
          :key="`grid-${i}`"
          :x1="PAD_L"
          :y1="PAD_T + (PLOT_H * (i - 1)) / 4"
          :x2="W - PAD_R"
          :y2="PAD_T + (PLOT_H * (i - 1)) / 4"
          stroke="#E1E3DE"
          stroke-dasharray="3 3"
        />

        <!-- Independent Colored Y-Axes -->
        <g v-for="m in activeKeys" :key="`axis-${m}`">
          <line
            :x1="AXIS_POSITIONS[m].lineX"
            :y1="PAD_T"
            :x2="AXIS_POSITIONS[m].lineX"
            :y2="PAD_T + PLOT_H"
            :stroke="seriesConfigs[m].dotColor"
            stroke-width="2"
            stroke-linecap="round"
          />
          <text
            :x="AXIS_POSITIONS[m].titleX"
            y="16"
            :text-anchor="AXIS_POSITIONS[m].anchor"
            :fill="seriesConfigs[m].dotColor"
            font-size="11"
            font-weight="700"
            font-family="Instrument Sans"
          >
            {{ seriesConfigs[m].axisTitle }}
          </text>
          <text
            v-for="i in 5"
            :key="`tick-${m}-${i}`"
            :x="AXIS_POSITIONS[m].x"
            :y="PAD_T + (PLOT_H * (i - 1)) / 4 + 4"
            :text-anchor="AXIS_POSITIONS[m].anchor"
            :fill="seriesConfigs[m].dotColor"
            font-size="11"
            font-family="Source Code Pro"
          >
            {{
              seriesConfigs[m].formatTick(
                seriesConfigs[m].max -
                  ((seriesConfigs[m].max - seriesConfigs[m].min) * (i - 1)) / 4
              )
            }}
          </text>
        </g>

        <!-- Hover Guide Line -->
        <line
          :x1="guideX"
          :y1="PAD_T"
          :x2="guideX"
          :y2="PAD_T + PLOT_H"
          stroke="#707971"
          stroke-width="1"
          stroke-dasharray="3 3"
          :opacity="hoveredPeriodIdx !== null ? 1 : 0.4"
        />

        <!-- Grouped Gradient Bars -->
        <rect
          v-for="bar in barGeometry"
          :key="bar.key"
          :x="bar.x"
          :y="bar.y"
          :width="bar.width"
          :height="bar.height"
          rx="3"
          :fill="`url(#grad-bar-${bar.metric})`"
        />

        <!-- X-Axis Labels -->
        <text
          v-for="(lbl, idx) in labels"
          :key="`xlabel-${lbl}`"
          :x="PAD_L + stepX * idx + stepX / 2"
          :y="H - 12"
          text-anchor="middle"
          fill="#404942"
          font-size="12"
          font-family="Instrument Sans"
        >
          {{ idx % Math.ceil(labels.length / 8) === 0 ? lbl : '' }}
        </text>

        <!-- Polylines & Data Dots -->
        <g v-for="series in lineGeometry" :key="`line-${series.metric}`">
          <polyline
            fill="none"
            :stroke="`url(#grad-line-${series.metric})`"
            stroke-width="2.75"
            stroke-linecap="round"
            stroke-linejoin="round"
            :points="series.pointsAttr"
          />
          <circle
            v-for="(pt, pIdx) in series.points"
            :key="`pt-${series.metric}-${pIdx}`"
            :cx="pt.x"
            :cy="pt.y"
            r="4"
            fill="#FFFFFF"
            :stroke="series.dotColor"
            stroke-width="2.25"
          />
        </g>

        <!-- Hit Targets -->
        <rect
          v-for="(lbl, idx) in labels"
          :key="`hit-${lbl}`"
          class="cursor-crosshair"
          :data-period-idx="idx"
          :x="PAD_L + stepX * idx"
          :y="PAD_T"
          :width="stepX"
          :height="PLOT_H"
          fill="transparent"
          @mouseenter="onPeriodHover(idx, $event)"
          @mousemove="onPeriodHover(idx, $event)"
        />
      </svg>

      <!-- Tooltip -->
      <div
        data-testid="chart-tooltip"
        :style="tooltipStyle"
        class="pointer-events-none absolute z-20 min-w-[220px] bg-light-surface-container-lowest border border-light-outline-variant rounded-md shadow-lg p-gutter-sm text-light-on-surface"
      >
        <div class="text-label-sm font-label font-bold text-light-on-surface-variant mb-1">
          {{ labels[activePeriodIdx] }}
        </div>
        <div class="flex flex-col gap-1">
          <div
            v-for="m in activeKeys"
            :key="`tip-${m}`"
            class="flex items-center justify-between gap-gutter-md"
          >
            <span class="inline-flex items-center gap-1.5 font-body text-body-sm text-light-on-surface">
              <span
                class="w-2.5 h-2.5 rounded-full shrink-0"
                :style="{ backgroundColor: seriesConfigs[m].dotColor }"
                aria-hidden="true"
              />
              <span>{{ seriesConfigs[m].label }}</span>
            </span>
            <span class="font-mono text-mono-sm text-light-on-surface tabular-nums">
              {{ seriesConfigs[m].formatVal(trends[m][activeTf][activePeriodIdx] ?? 0) }}
            </span>
          </div>
        </div>
      </div>
    </div>

    <p
      v-else
      data-testid="trends-empty"
      class="py-gutter-xl text-center font-body text-body-md text-light-on-surface-variant"
    >
      No metrics selected. Choose one or more metrics above to display trends.
    </p>
  </section>
</template>
