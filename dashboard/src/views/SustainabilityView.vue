<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import AppShell from '@/components/AppShell.vue';
import QueryState from '@/components/QueryState.vue';
import CursorButtons from '@/components/CursorButtons.vue';
import Targets from '@/features/overview/Targets.vue';
import Scenario from '@/features/impact/Scenario.vue';
import type { Breakdown } from '@/features/impact/sci';
import { useResource } from '@/api/queries';
import { useCommand } from '@/features/command';
import { useAccess } from '@/features/access';
import { usePages } from '@/features/pages';
import { demoTarget } from '@/data/workspace';
import { useTelemetryStore } from '@/stores/telemetry';
const store = useTelemetryStore(),
  route = useRoute();
const { govern } = useAccess(),
  { execute, pending, error, message } = useCommand();
const repo = ref(String(route.query.repo || '')),
  scan = ref(String(route.query.scan || ''));
const {
  data,
  busy,
  error: problem,
  retry
} = useResource<Breakdown>(
  () => 'scanSci',
  () => ({ scanUuid: scan.value }),
  () => {
    const row = store.repositories.find((r) => r.name === repo.value);
    return { sciGPer1kReq: row?.sciGPer1kReq, methodologyVersion: 'Demo' };
  },
  () => !!scan.value
);
type Goal = { annualKg: number; annualKwh: number };
const target = useResource<{ config: Goal | null }>(
  () => 'getTarget',
  () => ({}),
  () => ({ config: demoTarget.value }),
  () => govern.value
);
const goal = ref<Goal>();
watch(
  target.data,
  (v) => {
    if (v) goal.value = { ...(v.config || { annualKg: 0, annualKwh: 0 }) };
  },
  { immediate: true }
);
async function save() {
  if (!goal.value) return;
  const body = { ...goal.value };
  await execute('saveTarget', {}, body, () => (demoTarget.value = body), [
    'targetProgress',
    'getTarget'
  ]);
}
import { reductions, type Sample } from '@/features/impact/measurements';
import ImportSample from '@/features/impact/ImportSample.vue';
const before = ref<Sample>();
const after = ref<Sample>();
const delta = computed(() => before.value && after.value && reductions(before.value, after.value));
watch(repo, () => {
  before.value = after.value = undefined;
});
const samples = usePages<Sample>(
  () => 'listMeasurements',
  () => ({ repo: repo.value }),
  () => []
);
const level = computed(() =>
  store.dataMode === 'mock'
    ? 'Demo'
    : data.value?.model
      ? 'Modeled'
      : data.value?.sciGPer1kReq != null
        ? 'Reported without model'
        : 'Unavailable'
);
</script>
<template>
  <AppShell>
    <div class="toolbar">
      <h1>Sustainability</h1>
      <RouterLink :to="{ path: '/scans', query: { repo } }">Choose a scan</RouterLink>
    </div>
    <section class="panel">
      <h2>SCI Explorer</h2>
      <p>
        SCI = (energy × grid intensity + embodied emissions) / functional units. Here each
        functional unit represents 1,000 requests.
      </p>
      <div class="toolbar">
        <label
          >Repository<input v-model.lazy.trim="repo" maxlength="200" @change="scan = ''" /></label
        ><label>Scan UUID<input v-model.lazy.trim="scan" /></label>
      </div>
      <QueryState :busy="busy" :error="problem" @retry="retry()" />
      <div v-if="data" class="stack">
        <div class="tiles">
          <article>
            {{ level }} · SCI<strong>{{ data.sciGPer1kReq?.toFixed(3) ?? '—' }}</strong
            >g CO₂e / 1,000 requests
          </article>
          <article>
            Operational emissions<strong>{{ data.operationalG ?? '—' }} g</strong>
          </article>
          <article>
            Embodied emissions<strong>{{ data.embodiedG ?? '—' }} g</strong>
          </article>
        </div>
        <p v-if="data.model">
          {{ data.model.profile }} · {{ data.model.operationalKwh }} kWh ·
          {{ data.model.gridGPerKwh }} g CO₂e/kWh · PUE {{ data.model.pue }} ·
          {{ data.model.annualRequests }} annual requests
        </p>
        <p v-else>
          Model inputs unavailable. A reported value alone cannot establish measured energy use.
        </p>
        <p>Scanner version · {{ data.scannerVersion || 'Unavailable' }}</p>
        <details>
          <summary>
            Methodology {{ data.methodologyVersion || 'unavailable' }} and provenance
          </summary>
          <pre>{{ JSON.stringify(data.provenance || {}, null, 2) }}</pre>
        </details>
      </div>
      <p v-else-if="!scan">Open a scan or enter its ID to see its calculation.</p>
    </section>
    <Targets />
    <form v-if="govern && goal" class="panel" @submit.prevent="save">
      <h2>Organization targets</h2>
      <div class="toolbar">
        <label
          >Annual kg CO₂e<input
            v-model.number="goal.annualKg"
            type="number"
            required
            min="0"
            step="any"
        /></label>
        <label
          >Annual kWh<input
            v-model.number="goal.annualKwh"
            type="number"
            required
            min="0"
            step="any"
        /></label>
        <button :disabled="pending">Save targets</button>
      </div>
      <p role="status">{{ message }}</p>
      <p v-if="error" role="alert">{{ error }}</p>
    </form>
    <Scenario :repo="repo" />
    <section class="panel">
      <h2>Measured samples</h2>
      <ImportSample
        v-if="
          store.dataMode === 'api' &&
          !['viewer', 'security_auditor'].includes(store.userSession.role)
        "
        :repo="repo"
      />
      <p v-if="before || after">
        Baseline {{ before?.measuredAt || '—' }} · Candidate {{ after?.measuredAt || '—' }}
      </p>
      <p v-if="delta">
        Change per 1,000 requests · Energy reduction {{ delta.energy.toPrecision(4) }} ±
        {{ delta.error.toPrecision(3) }} kWh · Calculated carbon reduction
        {{ delta.carbon.toPrecision(4) }} g CO₂e. Negative values indicate increases. Uncertainty
        covers energy only.
      </p>
      <p v-else-if="before && after" role="alert">
        Choose successive, non-overlapping windows with the same repository, boundary, sources and
        recorded uncertainty.
      </p>
      <QueryState
        :busy="samples.busy.value"
        :error="samples.error.value"
        :empty="!samples.data.value?.items.length"
        @retry="samples.retry()"
      />
      <article v-for="m in samples.data.value?.items" :key="m.sourceId">
        <strong>{{ m.repository }} · {{ m.boundary }}</strong>
        <p>
          {{ m.energySource || 'Source unknown' }} · {{ m.windowStart || 'Start unknown' }} →
          {{ m.measuredAt }} · {{ m.energyKwh }} kWh · {{ m.intensitySource }} ·
          {{ m.breakdown.sciGPer1kReq }} g CO₂e / 1,000 requests
        </p>
        <button @click="before = m">Use as baseline</button>
        <button @click="after = m">Use as candidate</button>
      </article>
      <CursorButtons
        :previous="samples.previous.value"
        :next="samples.next.value"
        @back="samples.back"
        @forward="samples.forward"
      />
    </section>
  </AppShell>
</template>
