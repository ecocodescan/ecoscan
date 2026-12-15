<script setup lang="ts">
import { ref } from 'vue';
import { useResource } from '@/api/queries';
import { useTelemetryStore } from '@/stores/telemetry';
import QueryState from '@/components/QueryState.vue';
const store = useTelemetryStore();
const choices = {
  score: 'Eco-Score',
  improvement: 'Score change',
  sci: 'SCI per 1,000 requests',
  energy: 'Waste reduction %',
  carbon: 'Emissions reduction %',
  coverage: 'Fresh coverage %',
  remediation: 'Resolved findings'
};
const category = ref<keyof typeof choices>('score'),
  days = ref(90);
type Rank = { id: number; name: string; value: number; place: number; start?: string; end?: string };
const { data, error, busy, retry } = useResource<{ items: Rank[] }>(
  () => 'challenge',
  () => ({ days: days.value, category: category.value }),
  () => {
    const fleet = new Map<number, number>();
    if (category.value === 'remediation')
      for (const row of store.repositories)
        fleet.set(row.teamId, (fleet.get(row.teamId) || 0) + row.scanComparison.resolvedIssues);
    const list = store.teams
      .filter((t) => t.gate !== 'PENDING' && t.grade !== 'N/A')
      .map((t) => {
        const c = category.value;
        const series =
          t.trends[c === 'energy' ? 'energy' : c === 'carbon' ? 'co2' : 'score'][
            days.value === 365 ? 'year' : days.value === 90 ? 'qtr' : 'wow'
          ];
        const first = series[0] || 0,
          last = series.at(-1) || 0;
        const value =
          c === 'score'
            ? t.score
            : c === 'sci'
              ? t.sciGPer1kReq
              : c === 'coverage'
                ? 100
                : c === 'remediation'
                  ? fleet.get(t.id) || 0
                  : c === 'improvement'
                    ? last - first
                    : first
                      ? (100 * (first - last)) / first
                      : 0;
        return { name: t.name, id: t.id, value, place: 0 };
      })
      .sort((a, b) => (category.value === 'sci' ? a.value - b.value : b.value - a.value) || a.id - b.id);
    list.forEach((row, i) => {
      row.place = i && row.value === list[i - 1]!.value ? list[i - 1]!.place : i + 1;
    });
    return { items: list.slice(0, 25) };
  }
);
</script>
<template>
  <section class="panel">
    <div class="toolbar">
      <h2>Carbon Challenge</h2>
      <label
        >Category<select v-model="category">
          <option v-for="(label, key) in choices" :key="key" :value="key">{{ label }}</option>
        </select></label
      >
      <label v-if="!['score', 'sci', 'coverage'].includes(category)"
        >Window<select v-model.number="days">
          <option value="30">30 days</option>
          <option value="90">90 days</option>
          <option value="365">365 days</option>
        </select></label
      >
    </div>
    <p>
      Top 25 eligible teams. Equal values share rank. Pending teams are excluded. Lower SCI ranks first.
      Coverage counts scans in the last seven days.
    </p>
    <p>
      Changes compare the first and last available daily observations within the window. Membership and
      workload may change. Emissions changes are estimates.
    </p>
    <QueryState :busy="busy" :error="error" :empty="!data?.items.length" @retry="retry()" />
    <div class="tiles">
      <article v-for="r in data?.items.slice(0, 3)" :key="r.id">
        #{{ r.place }} · {{ r.name }}<strong>{{ r.value.toFixed(2) }}</strong>
      </article>
    </div>
    <details>
      <summary>View all qualifying positions</summary>
      <div class="toolbar" v-for="r in data?.items" :key="r.id">
        #{{ r.place }}
        <RouterLink :to="{ name: 'team-detail', params: { teamName: r.name } }">{{
          r.name
        }}</RouterLink>{{ r.value.toFixed(2) }} <small v-if="r.start">{{ r.start }} — {{ r.end }}</small>
      </div>
    </details>
  </section>
</template>
