<script setup lang="ts">
import { computed } from 'vue';
import { useTelemetryStore } from '@/stores/telemetry';
import { useResource } from '@/api/queries';
import { usePages } from '@/features/pages';
import CursorButtons from '@/components/CursorButtons.vue';
import QueryState from '@/components/QueryState.vue';
import type { SustainabilityFinding } from '@/types/telemetry';
import { githubSource } from './occurrences';
import type { Scan, Comparison } from './model';
const props = defineProps<{ scan: Scan }>();
const store = useTelemetryStore();
const args = () => ({ scanUuid: props.scan.scanUuid });
const repo = computed(() => store.getRepositoryByName(props.scan.repository));
const comparison = useResource<Comparison>(
  () => 'scanComparison',
  args,
  () => ({ ...repo.value!.scanComparison, regression: repo.value!.scanComparison.newlyAdded > 0 })
);
const { data, error, busy, retry, previous, next, forward, back } = usePages<SustainabilityFinding>(
  () => 'scanFindings',
  args,
  () => repo.value?.findings || []
);
</script>
<template>
  <section class="panel">
    <div class="toolbar">
      <h2>{{ scan.repository }} · {{ scan.gitBranch }}</h2>
      <RouterLink
        :to="{ path: '/sustainability', query: { scan: scan.scanUuid, repo: scan.repository } }"
        >Explore SCI</RouterLink
      >
    </div>
    <p>
      {{ scan.scanScope || 'Legacy scope' }} · Expected pack
      {{ scan.expectedPackVersion || 'none' }} · Supplied {{ scan.rulePackVersion || 'none' }} ·
      Rules <code>{{ scan.rulesetVersion || 'unknown' }}</code>
    </p>
    <p>
      Scan {{ scan.scanUuid }} · Commit {{ scan.gitCommit || 'unavailable' }} · {{ scan.gcpRegion }}
    </p>
    <p>Observed {{ scan.observedAt || 'unavailable' }} · Received {{ scan.recordedAt }}</p>
    <QueryState
      :busy="comparison.busy.value"
      :error="comparison.error.value"
      @retry="comparison.retry()"
    />
    <p v-if="comparison.data.value">
      Provider comparison · {{ comparison.data.value.newlyAdded }} added ·
      {{ comparison.data.value.resolvedIssues }} resolved ·
      {{ comparison.data.value.regression ? 'Regression' : 'No regression flagged' }}
    </p>
    <h3>Findings recorded in this scan</h3>
    <QueryState :busy="busy" :error="error" :empty="!data?.items.length" @retry="retry()" />
    <article v-for="f in data?.items" :key="f.id">
      <strong>{{ f.severity }} · {{ f.ruleId }} · {{ f.ruleName }}</strong>
      <p>
        <a
          v-if="githubSource(scan, f.location)"
          :href="githubSource(scan, f.location)"
          target="_blank"
          rel="noreferrer"
          >{{ f.location }}</a
        ><span v-else>{{ f.location }}</span> · {{ f.suggestedFix }}
      </p>
    </article>
    <CursorButtons :previous="previous" :next="next" @back="back" @forward="forward" />
  </section>
</template>
