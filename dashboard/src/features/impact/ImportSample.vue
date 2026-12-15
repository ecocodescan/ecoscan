<script setup lang="ts">
import { ref } from 'vue';
import { useCommand } from '@/features/command';
const props = defineProps<{ repo: string }>();
const { execute, pending, message, error } = useCommand();
const id = ref(crypto.randomUUID());
function changeId() {
  id.value = crypto.randomUUID();
}
const quantities = ['energyKwh', 'energyErrorKwh', 'gridGPerKwh', 'embodiedG', 'requests'];
async function record(event: Event) {
  const form = event.target as HTMLFormElement;
  const fields = new FormData(form);
  const body: Record<string, unknown> = {
    ...Object.fromEntries(fields),
    repository: props.repo,
    sourceId: id.value
  };
  for (const k of quantities) body[k] = Number(fields.get(k));
  for (const k of ['windowStart', 'measuredAt'])
    body[k] = new Date(String(fields.get(k))).toISOString();
  if (await execute('recordMeasurement', {}, body, () => undefined, ['listMeasurements'])) {
    id.value = crypto.randomUUID();
    form.reset();
  }
}
</script>
<template>
  <details>
    <summary>Record a measured window</summary>
    <p>
      Choose a repository in SCI Explorer. Times use your local timezone. Supply meter uncertainty
      in kWh and allocated embodied emissions in grams.
    </p>
    <form @submit.prevent="record" @input="changeId">
      <fieldset class="toolbar" :disabled="pending || !repo">
        <label>Start<input name="windowStart" type="datetime-local" required /></label>
        <label>End<input name="measuredAt" type="datetime-local" required /></label>
        <label>System boundary<input name="boundary" maxlength="240" required /></label>
        <label>Energy source<input name="energySource" maxlength="160" required /></label>
        <label>Grid source<input name="intensitySource" maxlength="160" required /></label>
        <label
          v-for="(label, i) in [
            'Energy (kWh)',
            'Uncertainty (± kWh)',
            'Grid (g CO₂e/kWh)',
            'Embodied (g CO₂e)',
            'Requests'
          ]"
          :key="label"
        >
          {{ label
          }}<input
            :name="quantities[i]"
            type="number"
            :min="i === 4 ? 1 : 0"
            :step="i === 4 ? 1 : 'any'"
            required
          />
        </label>
        <button>Record for {{ repo }}</button>
      </fieldset>
      <p role="alert" v-if="error">{{ error }}</p>
      <p role="status">{{ message }}</p>
    </form>
  </details>
</template>
