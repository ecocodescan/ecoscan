<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import AppShell from '@/components/AppShell.vue';
import { useAccess } from '@/features/access';
import { useTelemetryStore } from '@/stores/telemetry';
import { exportReport, type Report, type Row } from '@/features/reports/export';
import type { Operation } from '@/api/operations';
import type { Params } from '@/api/client';
import { matchingFindings } from '@/data/reviews';

const store = useTelemetryStore(),
  route = useRoute(),
  { audit } = useAccess();
const columns = {
  executive: [
    'organizationName',
    'ecoScore',
    'teamsCount',
    'reposCount',
    'grade',
    'co2EmissionsKgYr',
    'avoidableWasteKwh',
    'qualityGatePassRate'
  ],
  teams: ['name', 'score', 'reposCount', 'grade', 'gate', 'co2EmissionsKgYr', 'avoidableWasteKwh'],
  repositories: [
    'name',
    'teamName',
    'defaultBranch',
    'language',
    'score',
    'gate',
    'openIssues',
    'co2KgYr',
    'totalEnergyKwh',
    'sciGPer1kReq'
  ],
  gates: ['name', 'teamName', 'score', 'grade', 'gate', 'openIssues'],
  findings: [
    'repository',
    'ruleId',
    'severity',
    'location',
    'assignee',
    'status',
    'revision',
    'firstSeen',
    'lastSeen',
    'expiresAt'
  ],
  coverage: ['repository', 'defaultBranch', 'status', 'gate', 'observedAt'],
  methodology: [
    'repository',
    'scanUuid',
    'gitBranch',
    'observedAt',
    'recordedAt',
    'gcpRegion',
    'gate',
    'sciGPer1kReq',
    'co2KgYr'
  ],
  audit: ['actorEmail', 'action', 'resourceType', 'resourceId', 'createdAt', 'requestId']
};
type Kind = keyof typeof columns;
const ops: Record<Kind, Operation> = {
  executive: 'getOverview',
  teams: 'listTeams',
  repositories: 'listRepositories',
  gates: 'listRepositories',
  findings: 'listFindings',
  coverage: 'repositoryHealth',
  methodology: 'listScans',
  audit: 'listAuditEvents'
};
const kinds = computed(() => Object.keys(columns).filter((k) => k !== 'audit' || audit.value));
const requested = String(route.query.type || '');
const kind = ref<Kind>(
  kinds.value.includes(requested)
    ? (requested as Kind)
    : route.query.team || route.query.repo
      ? 'repositories'
      : 'executive'
);
const repo = ref(String(route.query.repo || '')),
  team = ref(Number(route.query.team) || 0),
  gate = ref('');
const report = ref<Report>(),
  problem = ref(''),
  running = ref(false),
  page = ref(0);
const rows = computed(() => report.value?.rows.slice(page.value * 25, (page.value + 1) * 25));
const filters = computed(() => {
  const result: Record<string, string | number> = {};
  if (['repositories', 'gates', 'methodology'].includes(kind.value) && team.value)
    result.team_id = team.value;
  if (['repositories', 'gates'].includes(kind.value)) {
    if (repo.value) result.search = repo.value;
    if (gate.value) result.gate = gate.value;
  }
  if (['findings', 'coverage', 'methodology'].includes(kind.value) && repo.value)
    result.repo = repo.value;
  if (kind.value === 'findings')
    for (const k of ['assignee', 'search', 'severity', 'status'])
      if (route.query[k]) result[k] = String(route.query[k]);
  return result;
});
let controller: AbortController | undefined;
function clear() {
  controller?.abort();
  report.value = undefined;
  page.value = 0;
  problem.value = '';
}
watch([kind, filters, () => store.userSession.sessionId], clear, { flush: 'sync' });
onUnmounted(clear);
function project(record: object): Row {
  const fields = record as Record<string, unknown>;
  return Object.fromEntries(
    columns[kind.value].map((k) => {
      const v = fields[k];
      return [
        k,
        k === 'sciGPer1kReq' && fields.gate === 'PENDING'
          ? null
          : typeof v === 'string' || typeof v === 'boolean' || typeof v === 'number'
            ? v
            : null
      ];
    })
  );
}
async function demo(): Promise<object[]> {
  const f = filters.value;
  const list = store.repositories.filter(
    (r) =>
      (!f.team_id || r.teamId === f.team_id) &&
      (!f.gate || f.gate === r.gate) &&
      (!f.repo || r.name === f.repo) &&
      (!f.search ||
        kind.value === 'findings' ||
        r.name.toLowerCase().includes(String(f.search).toLowerCase()))
  );
  switch (kind.value) {
    case 'executive':
      return [store.overview];
    case 'teams':
      return store.teams;
    case 'audit':
      return [];
    case 'coverage':
      return list.map((r) => ({
        repository: r.name,
        defaultBranch: r.defaultBranch,
        gate: r.gate,
        status: r.grade === 'N/A' ? 'unscanned' : 'current'
      }));
    case 'methodology':
      return (await import('@/features/scans/model')).demoScans(list);
    case 'findings': {
      const records = [];
      for (const record of matchingFindings(list, f)) {
        records.push(record);
        if (records.length > 10000) break;
      }
      return records;
    }
    default:
      return list;
  }
}
async function generate() {
  if (running.value || !kinds.value.includes(kind.value)) return;
  clear();
  running.value = true;
  controller = new AbortController();
  const { signal } = controller;
  try {
    const client = store.buildAuthenticatedClient(),
      out: Row[] = [];
    const cap = 10000;
    let partial = false;
    if (store.dataMode === 'mock') {
      const records = await demo();
      partial = records.length > cap;
      out.push(...records.slice(0, cap).map(project));
    } else if (kind.value === 'executive')
      out.push(project(await client.operation<object>('getOverview', {}, undefined, signal)));
    else {
      const seen = new Set<string>();
      let args: Params = { ...filters.value, limit: 200 };
      while (!signal.aborted) {
        const response = await client.operation<{
          items: object[];
          nextAfter?: number;
          nextCursor?: string;
        }>(ops[kind.value], args, undefined, signal);
        out.push(...response.items.map(project));
        const token =
          kind.value === 'audit'
            ? response.nextCursor
              ? out.length
              : undefined
            : (response.nextAfter ?? response.nextCursor);
        if (!token) break;
        if (!response.items.length || seen.has(String(token)))
          throw new Error('Export stopped at a repeated page.');
        seen.add(String(token));
        if (out.length >= cap) {
          partial = true;
          break;
        }
        args = {
          ...args,
          [kind.value === 'audit' ? 'offset' : response.nextAfter ? 'after' : 'cursor']: token
        };
      }
    }
    if (!signal.aborted)
      report.value = {
        category: kind.value,
        organization: store.userSession.organization,
        generatedAt: new Date().toISOString(),
        source: store.dataMode,
        rows: out,
        partial,
        filters: filters.value
      };
  } catch (e) {
    if (!signal.aborted) problem.value = String(e);
  } finally {
    running.value = false;
  }
}
function printReport() {
  window.print();
}
</script>
<template>
  <AppShell>
    <div class="toolbar"><h1>Reports</h1></div>
    <section class="panel no-print">
      <form class="toolbar" @submit.prevent="generate">
        <label
          >Report<select v-model="kind">
            <option v-for="k in kinds" :key="k">{{ k }}</option>
          </select></label
        >
        <label v-if="!['audit', 'teams', 'executive'].includes(kind)"
          >Repository<input v-model.trim="repo" maxlength="120"
        /></label>
        <label v-if="['repositories', 'methodology', 'gates'].includes(kind)"
          >Team ID (0 for all)<input v-model.number="team" type="number" min="0"
        /></label>
        <label v-if="['repositories', 'gates'].includes(kind)"
          >Gate<select v-model="gate">
            <option value="">All</option>
            <option>PASSED</option>
            <option>FAILED</option>
            <option>PENDING</option>
          </select></label
        >
        <button class="action" :disabled="running">Generate report</button
        ><button type="button" v-if="running" @click="clear">Cancel</button>
      </form>
      <p>
        Scope · {{ JSON.stringify(filters) }}. Directory reports use substring search. Exports include up
        to 10,000 rows and may contain personal or repository data.
      </p>
      <p role="alert" v-if="problem">{{ problem }}</p>
    </section>
    <section v-if="report" class="panel">
      <h2>{{ report.organization }} · {{ report.category }} · {{ report.source }}</h2>
      <p role="status">
        {{ report.generatedAt }} · {{ report.rows.length }} rows
        {{ report.partial ? '· Partial export. Narrow the filters for remaining records.' : '' }}
      </p>
      <div v-if="report.rows.length" class="toolbar">
        <button @click="exportReport(report, 'csv')">Download CSV</button
        ><button @click="exportReport(report, 'json')">Download JSON</button
        ><button @click="printReport">Print current page</button>
      </div>
      <div class="scroll-table">
        <table class="records">
          <thead>
            <tr>
              <th v-for="c in columns[kind]" :key="c">{{ c }}</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="(r, i) in rows" :key="i">
              <td v-for="c in columns[kind]" :key="c">{{ r[c] ?? '—' }}</td>
            </tr>
          </tbody>
        </table>
      </div>
      <div class="toolbar">
        <button :disabled="!page" @click="page--">Previous</button>Page {{ page + 1
        }}<button :disabled="(page + 1) * 25 >= report.rows.length" @click="page++">Next</button>
      </div>
    </section>
  </AppShell>
</template>
