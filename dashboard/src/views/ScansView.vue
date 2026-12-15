<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import AppShell from '@/components/AppShell.vue';
import QueryState from '@/components/QueryState.vue';
import CursorButtons from '@/components/CursorButtons.vue';
import { useTelemetryStore } from '@/stores/telemetry';
import { usePages } from '@/features/pages';
import { useResource } from '@/api/queries';
import { demoScans, type Scan, type Branch, type Health } from '@/features/scans/model';
import Occurrences from '@/features/scans/Occurrences.vue';
import ScanEvidence from '@/features/scans/ScanEvidence.vue';

const store = useTelemetryStore(),
  route = useRoute(),
  router = useRouter();
const view = computed(() => String(route.query.view || 'history'));
const repo = ref(String(route.query.repo || '')),
  branch = ref(String(route.query.branch || ''));
const days = ref(7),
  job = ref(''),
  jobId = ref('');
const team = computed(() => Number(route.query.team) || undefined);
const selected = ref<Scan>(),
  baseline = ref<Scan>();
const rows = computed(() =>
  store.repositories.filter(
    (r) => (!repo.value || r.name === repo.value) && (!team.value || team.value === r.teamId)
  )
);
const mock = computed(() => demoScans(rows.value));
const scans = usePages<Scan>(
  () => 'listScans',
  () => ({ repo: repo.value, branch: branch.value, team_id: team.value }),
  () => mock.value.filter((s) => !branch.value || s.gitBranch === branch.value),
  () => view.value === 'history',
  true
);
const branches = usePages<Branch>(
  () => 'repositoryBranches',
  () => ({ repo: repo.value }),
  () =>
    mock.value.slice(0, 2).map((s, i) => ({
      branch: i === 0 ? s.gitBranch : 'feature/efficiency',
      default: i === 0,
      gate: s.gate,
      score: s.ecoScore,
      scanUuid: s.scanUuid,
      observedAt: s.recordedAt
    })),
  () => view.value === 'branches' && !!repo.value
);
const health = usePages<Health>(
  () =>
    view.value === 'stale'
      ? 'staleRepositories'
      : view.value === 'unscanned'
        ? 'unscannedRepositories'
        : 'repositoryHealth',
  () => ({ repo: repo.value, days: view.value === 'unscanned' ? undefined : days.value }),
  () =>
    rows.value
      .map((r, i) => ({
        repository: r.name,
        defaultBranch: r.defaultBranch,
        status: r.grade === 'N/A' ? 'unscanned' : i % 11 >= days.value ? 'stale' : 'current',
        gate: r.gate,
        observedAt:
          r.grade === 'N/A' ? undefined : new Date(Date.now() - (i % 11) * 86400000).toISOString()
      }))
      .filter((r) => view.value === 'health' || r.status === view.value),
  () => ['health', 'stale', 'unscanned'].includes(view.value)
);
const recent = useResource<{
  jobs: { jobId: string; state: string; queuedAt: string; attempts: number }[];
}>(
  () => 'recentJobs',
  () => ({}),
  () => ({ jobs: [{ jobId: 'demo', queuedAt: 'Demo', attempts: 1, state: 'completed' }] }),
  () => view.value === 'jobs'
);
const jobs = useResource<{
  state: string;
  attempts: number;
  queuedAt: string;
  finishedAt?: string;
}>(
  () => 'jobStatus',
  () => ({ jobId: jobId.value }),
  () => ({ state: 'completed', attempts: 1, queuedAt: 'Demo' }),
  () => !!jobId.value && view.value === 'jobs'
);
const active = computed(() =>
  view.value === 'history' ? scans : view.value === 'branches' ? branches : health
);
watch(
  () => [route.query.repo, route.query.branch],
  () => {
    repo.value = String(route.query.repo || '');
    branch.value = String(route.query.branch || '');
  }
);
watch([repo, branch], () => {
  selected.value = baseline.value = undefined;
  if (repo.value === (route.query.repo || '') && branch.value === (route.query.branch || ''))
    return;
  void router.replace({
    query: { ...route.query, repo: repo.value || undefined, branch: branch.value || undefined }
  });
});
const metrics = [
  'ecoScore',
  'totalIssues',
  'co2KgYr',
  'sciGPer1kReq',
  'avoidableWasteKwh'
] as const;
function metric(s: Scan, k: (typeof metrics)[number]) {
  return k === 'sciGPer1kReq' && s.gate === 'PENDING' ? null : s[k];
}
</script>
<template>
  <AppShell>
    <div class="toolbar">
      <h1>Scans</h1>
      <RouterLink
        v-for="name in ['history', 'branches', 'health', 'stale', 'unscanned', 'jobs']"
        :key="name"
        :class="{ action: view === name }"
        :to="{ query: { ...route.query, view: name } }"
        >{{ name }}</RouterLink
      >
    </div>
    <section v-if="view === 'jobs'" class="panel">
      <h2>Recent jobs</h2>
      <QueryState
        :busy="recent.busy.value"
        :error="recent.error.value"
        :empty="!recent.data.value?.jobs.length"
        @retry="recent.retry()"
      />
      <div class="toolbar" v-for="item in recent.data.value?.jobs" :key="item.jobId">
        <button @click="job = jobId = item.jobId">{{ item.jobId }}</button> {{ item.queuedAt }} ·
        {{ item.state }} · {{ item.attempts }} attempts
      </div>
      <form class="toolbar" @submit.prevent="jobId = job.trim()">
        <label>Job UUID<input v-model="job" required /></label><button>Look up job</button>
      </form>
      <QueryState :busy="jobs.busy.value" :error="jobs.error.value" @retry="jobs.retry()" />
      <p v-if="jobs.data.value">
        {{ jobs.data.value.state }} · {{ jobs.data.value.attempts }} attempts ·
        {{ jobs.data.value.queuedAt }} → {{ jobs.data.value.finishedAt || 'In queue' }}
        <button @click="jobs.retry()">Reload</button>
      </p>
    </section>
    <section v-else class="panel">
      <div class="toolbar">
        <label
          >Repository<input
            type="search"
            v-model.lazy.trim="repo"
            placeholder="org/repo"
            maxlength="200"
        /></label>
        <label v-if="view === 'history'"
          >Branch<input v-model.lazy.trim="branch" type="search" maxlength="128"
        /></label>
        <label v-if="view === 'stale' || view === 'health'"
          >Stale after days<input type="number" min="1" max="3650" v-model.lazy.number="days"
        /></label>
      </div>
      <p v-if="view === 'branches' && !repo">Enter the full repository name to compare branches.</p>
      <QueryState
        v-else
        :busy="active.busy.value"
        :error="active.error.value"
        :empty="!active.data.value?.items.length"
        @retry="active.retry()"
      />
      <template v-if="view === 'history'">
        <div v-for="s in scans.data.value?.items" :key="s.scanUuid" class="toolbar">
          <button @click="selected = s">{{ s.repository }} · {{ s.gitBranch }}</button
          ><span>{{ s.observedAt || s.recordedAt }}</span>
          <span
            >{{ s.scanScope || 'Legacy scope' }} ·
            {{
              s.promoted == null ? 'Promotion unknown' : s.promoted ? 'Promoted' : 'History only'
            }}</span
          >
          <span class="status" :data-gate="s.gate">{{ s.gate }}</span>{{ s.ecoScore }} points ·
          {{ s.totalIssues }} issues
          <button @click="baseline = s" :aria-pressed="s.scanUuid === baseline?.scanUuid">
            Set baseline
          </button>
        </div>
      </template>
      <template v-else-if="view === 'branches'">
        <div v-for="b in branches.data.value?.items" :key="b.scanUuid" class="toolbar">
          <RouterLink :to="{ path: '/sustainability', query: { repo, scan: b.scanUuid } }">{{
            b.branch
          }}</RouterLink>{{ b.default ? 'Default' : '' }} · {{ b.score }} · {{ b.gate }} ·
          {{ b.observedAt }}
          <RouterLink :to="{ query: { repo, view: 'history', branch: b.branch } }"
            >Show scans</RouterLink
          >
        </div>
      </template>
      <template v-else
        ><div v-for="h in health.data.value?.items" :key="h.repository" class="toolbar">
          <RouterLink :to="{ name: 'repository-detail', query: { repo: h.repository } }">{{
            h.repository
          }}</RouterLink>{{ h.defaultBranch }} · {{ h.status }} ·
          {{ h.observedAt || 'Never scanned' }} ·
          {{ h.gate }}
        </div></template
      >
      <CursorButtons
        :previous="active.previous.value"
        :next="active.next.value"
        @back="active.back"
        @forward="active.forward"
      />
    </section>
    <section v-if="view === 'history' && baseline" class="panel">
      <h2>Baseline · {{ baseline.repository }} · {{ baseline.recordedAt }}</h2>
      <p v-if="!selected || selected.repository !== baseline.repository">
        Select a scan of this repository to compare reported values.
      </p>
      <p
        v-else-if="
          selected.scanScope !== baseline.scanScope ||
          selected.rulesetVersion !== baseline.rulesetVersion ||
          selected.methodologyVersion !== baseline.methodologyVersion
        "
        role="alert"
      >
        Scope, rules or SCI methodology changed. Select a comparable baseline.
      </p>
      <template v-else
        ><Occurrences v-if="store.dataMode === 'api'" :baseline="baseline" :scan="selected" />
        <p>Check that measurement boundaries match before drawing conclusions.</p>
        <div class="tiles">
          <article v-for="k in metrics" :key="k">
            {{ k
            }}<strong>{{ metric(baseline, k) ?? '—' }} → {{ metric(selected, k) ?? '—' }}</strong>
          </article>
        </div></template
      >
    </section>
    <ScanEvidence v-if="selected && view === 'history'" :key="selected.scanUuid" :scan="selected" />
  </AppShell>
</template>
