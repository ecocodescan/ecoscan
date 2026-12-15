<script setup lang="ts">
import { ref, watch } from 'vue';
import { useTelemetryStore } from '@/stores/telemetry';
import { githubSource, compareOccurrences, type Occurrence } from './occurrences';
import type { Page } from '@/features/pages';
import type { Scan } from './model';
const props = defineProps<{ baseline: Scan; scan: Scan }>();
const store = useTelemetryStore();
const groups = ref<ReturnType<typeof compareOccurrences>>();
const error = ref('');
const busy = ref(false);
let controller: AbortController | undefined;
watch(
  () => [props.baseline.scanUuid, props.scan.scanUuid],
  (_, __, cleanup) => {
    groups.value = undefined;
    busy.value = false;
    error.value = '';
    cleanup(() => controller?.abort());
  },
  { immediate: true }
);
async function readAll(scan: Scan, signal: AbortSignal) {
  const client = store.buildAuthenticatedClient();
  const rows: Occurrence[] = [];
  let after = 0;
  for (let page = 0; page < 50; page++) {
    const data: Page<Occurrence> = await client.operation(
      'scanFindings',
      { scanUuid: scan.scanUuid, after, limit: 200 },
      undefined,
      signal
    );
    rows.push(...data.items);
    if (!data.nextAfter && rows.length === scan.totalIssues) return rows;
    if (!data.nextAfter || data.nextAfter <= after) break;
    after = data.nextAfter;
  }
  throw Error('The API returned incomplete evidence. Comparison stopped.');
}
async function run() {
  controller = new AbortController();
  const { signal } = controller;
  busy.value = true;
  error.value = '';
  try {
    const [base, scan] = await Promise.all([
      readAll(props.baseline, signal),
      readAll(props.scan, signal)
    ]);
    if (!signal.aborted) groups.value = compareOccurrences(base, scan);
  } catch (e) {
    if (!signal.aborted) error.value = e instanceof Error ? e.message : 'Comparison failed';
  } finally {
    if (!signal.aborted) busy.value = false;
  }
}
</script>
<template>
  <p v-if="!scan.scanScope || !scan.rulesetVersion">
    Legacy evidence has no verified scope. Only reported metrics are available.
  </p>
  <button v-else :disabled="busy" @click="run">
    {{ busy ? 'Loading both scans…' : 'Compare occurrences' }}
  </button>
  <p v-if="error" role="alert">{{ error }}</p>
  <div v-if="groups">
    <p>
      {{ groups.length }} fingerprint groups. Review decisions apply to every occurrence in a group.
      A moved line can retain its fingerprint.
    </p>
    <details v-for="(g, i) in groups" :key="i">
      <summary>
        {{ g.ruleId }} · {{ g.added }} added · {{ g.persisting }} persisting ·
        {{ g.resolved }} resolved
      </summary>
      <div v-for="side in ['before', 'after'] as const" :key="side">
        {{ side }} ({{ g[side].length }})
        <ul>
          <li v-for="(loc, j) in g[side]" :key="j">
            <a
              v-if="githubSource(side === 'before' ? baseline : scan, loc)"
              :href="githubSource(side === 'before' ? baseline : scan, loc)"
              target="_blank"
              rel="noreferrer"
              >{{ loc }}</a><code v-else>{{ loc }}</code>
          </li>
        </ul>
      </div>
    </details>
  </div>
</template>
