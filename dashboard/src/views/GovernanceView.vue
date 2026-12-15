<script setup lang="ts">
import { ref, watch, computed } from 'vue';
import { useRoute } from 'vue-router';
import AppShell from '@/components/AppShell.vue';
import QueryState from '@/components/QueryState.vue';
import Catalog from '@/features/governance/Catalog.vue';
import { useResource } from '@/api/queries';
import { useCommand } from '@/features/command';
import { useAccess } from '@/features/access';
import { demoPolicies, demoPack, type Policy } from '@/data/workspace';
import { useTelemetryStore } from '@/stores/telemetry';
import type { RepositoryRecord } from '@/types/telemetry';
const store = useTelemetryStore();
const { govern } = useAccess(),
  { execute, error, message, pending } = useCommand();
const repo = ref(String(useRoute().query.repo || ''));
const policy = useResource<{ config: Policy }>(
  () => 'effectivePolicy',
  () => ({ repo: repo.value }),
  () => ({ config: demoPolicies[repo.value] || demoPolicies['*']! })
);
const detail = useResource<RepositoryRecord | undefined>(
  () => 'getRepositoryDetail',
  () => ({ repo: repo.value }),
  () => store.repositories.find((r) => r.name === repo.value),
  () => !!repo.value
);
const rules = useResource<{
  config: { version: string; ruleIds: string[]; enforce?: boolean } | null;
}>(
  () => 'getRules',
  () => ({}),
  () => ({ config: demoPack.value })
);
const draft = ref<Policy>(),
  enforce = ref(false),
  version = ref(''),
  ids = ref('');
watch(policy.data, (v) => (draft.value = v ? { ...v.config } : undefined), { immediate: true });
watch(
  rules.data,
  (v) => {
    enforce.value = v?.config?.enforce ?? false;
    version.value = v?.config?.version || '';
    ids.value = v?.config?.ruleIds.join(', ') || '';
  },
  { immediate: true }
);
const preview = computed(() => {
  const r = detail.data.value,
    p = draft.value;
  if (!p || !r || r.gate === 'PENDING') return 'Unavailable';
  return r.score >= p.minScore &&
    r.sciGPer1kReq <= p.maxSci &&
    r.sqaleEdrPct <= p.maxEdr &&
    r.severity.critical === 0
    ? 'Pass'
    : 'Fail';
});
async function apply() {
  if (
    !draft.value ||
    repo.value === '*' ||
    !confirm('Apply thresholds to future scans for ' + (repo.value || 'the organization') + '?')
  )
    return;
  const body = { ...draft.value, repository: repo.value || undefined };
  await execute('savePolicy', {}, body, () => (demoPolicies[repo.value || '*'] = body), [
    'effectivePolicy'
  ]);
}
const chosen = computed(() =>
  [
    ...new Set(
      ids.value
        .toUpperCase()
        .split(/[,\s]+/)
        .filter(Boolean)
    )
  ].sort()
);
function toggle(id: string) {
  ids.value = (
    chosen.value.includes(id) ? chosen.value.filter((x) => x !== id) : [...chosen.value, id]
  ).join(', ');
}
function download() {
  const link = document.createElement('a');
  link.href = URL.createObjectURL(
    new Blob([JSON.stringify(rules.data.value?.config, null, 2)], { type: 'application/json' })
  );
  link.download = 'ecoscan-rules.json';
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
}
async function pack() {
  const ruleIds = chosen.value;
  if (!ruleIds.length || ruleIds.length > 5000 || ruleIds.some((id) => id.length > 64)) {
    error.value = 'Supply 1 to 5,000 valid IDs.';
    return;
  }
  if (!confirm('Replace the organization rule pack?')) return;
  const body = { version: version.value, ruleIds, enforce: enforce.value };
  await execute('saveRules', {}, body, () => (demoPack.value = body), ['getRules']);
}
</script>
<template>
  <AppShell>
    <div class="toolbar">
      <h1>Governance</h1>
      <RouterLink to="/findings?status=accepted">Accepted exceptions</RouterLink
      ><RouterLink to="/findings?status=false_positive">False positives</RouterLink>
    </div>
    <p v-if="error" role="alert">{{ error }}</p>
    <p v-if="message" role="status">{{ message }}</p>
    <form class="panel" @submit.prevent="apply">
      <h2>Effective quality gate</h2>
      <label
        >Repository scope<input
          v-model.lazy.trim="repo"
          maxlength="200"
          placeholder="Organization default"
      /></label>
      <QueryState :busy="policy.busy.value" :error="policy.error.value" @retry="policy.retry()" />
      <fieldset v-if="draft" :disabled="!govern || pending" class="toolbar">
        <label
          >Minimum score<input
            v-model.number="draft.minScore"
            type="number"
            min="0"
            max="100"
            step="any"
            required
        /></label>
        <label
          >Maximum SCI<input
            v-model.number="draft.maxSci"
            type="number"
            min="0"
            step="any"
            required
        /></label>
        <label
          >Maximum EDR %<input
            v-model.number="draft.maxEdr"
            type="number"
            min="0"
            max="100"
            step="any"
            required
        /></label>
        <button v-if="govern" class="action">Save policy</button>
      </fieldset>
      <p v-if="repo">
        Preview against current repository · {{ preview }}. Critical findings must be zero.
      </p>
      <p>Changes apply on future scans. A repository setting overrides the organization default.</p>
    </form>
    <form class="panel" @submit.prevent="pack">
      <h2>Organization rule pack</h2>
      <p>
        Select catalog entries below or enter custom IDs. Test with
        <code>ecoscan scan . --rule-pack ecoscan-rules.json --metadata-preview</code> before
        enforcing. Enforcement rejects uploads without the saved version and IDs.
      </p>
      <QueryState :busy="rules.busy.value" :error="rules.error.value" @retry="rules.retry()" />
      <fieldset class="stack" :disabled="!govern || pending || !rules.data.value">
        <label
          ><input type="checkbox" v-model="enforce" /> Require the saved pack for uploads</label
        >
        <label>Version<input v-model.trim="version" required maxlength="128" /></label>
        <label
          >Rule IDs<textarea v-model.trim="ids" placeholder="Comma-separated IDs" required /></label
        ><button v-if="govern">Save rule pack</button>
      </fieldset>
      <button v-if="rules.data.value?.config" type="button" @click="download">
        Download saved manifest
      </button>
    </form>
    <Catalog :selected="govern ? chosen : undefined" @toggle="toggle" />
  </AppShell>
</template>
