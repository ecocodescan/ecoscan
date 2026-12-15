<script setup lang="ts">
import { computed } from 'vue';
import { useResource } from '@/api/queries';
import { useTelemetryStore } from '@/stores/telemetry';
import QueryState from '@/components/QueryState.vue';
import { demoTarget } from '@/data/workspace';
type Goal = { annualKg: number; annualKwh: number };
interface Progress {
  target: Goal | null;
  annualKg: number | null;
  annualKwh: number | null;
  unmodeled: number;
}
const store = useTelemetryStore();
const { data, busy, error, retry } = useResource<Progress>(
  () => 'targetProgress',
  () => ({}),
  () => ({
    target: demoTarget.value,
    annualKg: store.overview.co2EmissionsKgYr,
    annualKwh: store.repositories.reduce((sum, r) => sum + r.totalEnergyKwh, 0),
    unmodeled: store.repositories.filter((r) => r.gate === 'PENDING' && r.grade !== 'N/A').length
  })
);
const metrics = computed(() => [
  { name: 'Carbon', unit: 'kg CO₂e', used: data.value?.annualKg, limit: data.value?.target?.annualKg },
  { name: 'Energy', unit: 'kWh', used: data.value?.annualKwh, limit: data.value?.target?.annualKwh }
]);
</script>
<template>
  <section class="panel">
    <div class="toolbar">
      <h2>Annual budgets</h2>
      <RouterLink to="/sustainability">Explore targets</RouterLink>
    </div>
    <QueryState :busy="busy" :error="error" @retry="retry()" />
    <div v-if="data" class="tiles">
      <article v-for="m in metrics" :key="m.name">
        {{ m.name }} · {{ m.unit }}
        <strong
          >{{ m.used?.toLocaleString() ?? 'Unavailable' }} /
          {{ m.limit?.toLocaleString() ?? 'No target' }}</strong
        >
        <template v-if="m.used != null && m.limit != null">
          <progress v-if="m.limit > 0" :aria-label="m.name" :value="m.used" :max="m.limit"></progress>
          {{ Math.abs(m.limit - m.used).toLocaleString() }}
          {{ m.used > m.limit ? 'over budget' : 'remaining' }}
        </template>
      </article>
    </div>
    <small v-if="data"
      >{{ data.unmodeled }} scanned repositories without a carbon model. Totals may be incomplete.</small
    >
  </section>
</template>
