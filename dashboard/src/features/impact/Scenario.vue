<script setup lang="ts">
import { reactive, ref, watch } from 'vue';
import { compare, type Inputs } from './sci';
import { useCommand } from '@/features/command';
import { useResource } from '@/api/queries';
type Region = { region: string; displayName: string; gridCarbonIntensityGKwh: number };
const regions = useResource<{ regions: Region[] }>(
  () => 'carbonRegions',
  () => ({}),
  () => ({
    regions: [
      { region: 'demo-a', displayName: 'Demo A', gridCarbonIntensityGKwh: 400 },
      { region: 'demo-b', displayName: 'Demo B', gridCarbonIntensityGKwh: 150 }
    ]
  })
);
function pick(values: Inputs, code: string) {
  const r = regions.data.value?.regions.find((row) => row.region === code);
  if (r) {
    values.gridGPerKwh = r.gridCarbonIntensityGKwh;
    source.value = 'Regional catalog and user inputs';
  }
}
const props = defineProps<{ repo: string }>();
const boundary = ref('Service workload'),
  source = ref('User scenario');
const rows = reactive({
  Baseline: { energyKwh: 100, gridGPerKwh: 400, embodiedG: 200, requests: 1000000 },
  Candidate: { energyKwh: 80, gridGPerKwh: 300, embodiedG: 200, requests: 1000000 }
});
const labels: Record<keyof Inputs, string> = {
  energyKwh: 'Energy (kWh)',
  gridGPerKwh: 'Grid (g CO₂e/kWh)',
  embodiedG: 'Embodied (g CO₂e)',
  requests: 'Requests'
};
const { execute, pending, error } = useCommand();
const result = ref<ReturnType<typeof compare>>();
watch([rows, boundary, source], () => {
  result.value = undefined;
});
async function calculate() {
  const sample = (values: Inputs) => ({
    ...values,
    sourceId: crypto.randomUUID(),
    measuredAt: new Date().toISOString(),
    repository: props.repo || 'scenario',
    boundary: boundary.value,
    intensitySource: source.value
  });
  result.value = await execute(
    'compareCarbon',
    {},
    { baseline: sample(rows.Baseline), candidate: sample(rows.Candidate) },
    () => compare(rows.Baseline, rows.Candidate)
  );
}
</script>
<template>
  <form class="panel" @submit.prevent="calculate">
    <h2>Carbon comparison</h2>
    <p>
      Scenario only. Adjust energy, regional grid intensity or embodied emissions within one boundary.
      These inputs are never recorded as measurements.
    </p>
    <fieldset :disabled="pending" class="stack">
      <div class="toolbar">
        <label>Boundary<input v-model.trim="boundary" required maxlength="240" /></label
        ><label>Intensity source<input v-model.trim="source" required maxlength="160" /></label>
      </div>
      <div class="tiles">
        <article v-for="(values, key) in rows" :key="key" class="stack">
          <h3>{{ key }}</h3>
          <label
            >Region preset<select @change="pick(values, ($event.target as HTMLSelectElement).value)">
              <option value="">Custom</option>
              <option
                v-for="region in regions.data.value?.regions"
                :key="region.region"
                :value="region.region"
              >
                {{ region.displayName }}
              </option>
            </select></label
          ><label v-for="(label, field) in labels" :key="field"
            >{{ label
            }}<input
              type="number"
              step="any"
              required
              :min="field === 'requests' ? 1 : 0"
              :max="field === 'requests' ? 1e18 : field === 'gridGPerKwh' ? 10000 : 1e9"
              v-model.number="values[field]"
          /></label>
        </article>
      </div>
      <button class="action">Compare scenarios</button>
    </fieldset>
    <p v-if="error" role="alert">{{ error }}</p>
    <output v-if="result"
      >{{ result.baseline.sciGPer1kReq.toFixed(3) }} → {{ result.candidate.sciGPer1kReq.toFixed(3) }} g
      CO₂e / 1,000 requests · Change {{ result.deltaGPer1kReq.toFixed(3) }}</output
    >
  </form>
</template>
