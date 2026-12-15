<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { useTelemetryStore } from '@/stores/telemetry';
import { queries, useDebounced, useResource } from '@/api/queries';
import { ApiError } from '@/api/client';
import AppShell from '@/components/AppShell.vue';
import BaseModal from '@/components/BaseModal.vue';
import QueryState from '@/components/QueryState.vue';
import CursorButtons from '@/components/CursorButtons.vue';
import { usePages } from '@/features/pages';
import { useAccess } from '@/features/access';
import { matchingFindings, demoReviews, demoEvents, type Finding, type Change } from '@/data/reviews';

const store = useTelemetryStore(),
  route = useRoute(),
  router = useRouter();
const { exceptions, review } = useAccess();
const search = ref(String(route.query.search || '')),
  term = useDebounced(search);
const filters = reactive({
  repo: String(route.query.repo || ''),
  severity: String(route.query.severity || ''),
  status: String(route.query.status || ''),
  assignee: String(route.query.assignee || '')
});
watch(
  () => route.query,
  (params) => {
    search.value = String(params.search || '');
    for (const key of Object.keys(filters) as (keyof typeof filters)[])
      filters[key] = String(params[key] || '');
  }
);
const args = computed(() => ({ ...filters, search: term.value }));
watch(args, (p) => {
  if (p.search !== search.value.trim()) return;
  if (Object.entries(p).some(([key, value]) => value !== (route.query[key] || ''))) {
    void router.replace({ query: Object.fromEntries(Object.entries(p).filter(([, v]) => v)) });
  }
});
function demo() {
  return matchingFindings(store.repositories, args.value);
}
const { data, error, busy, retry, next, previous, forward, back } = usePages<Finding>(
  () => 'listFindings',
  () => args.value,
  demo
);
const selected = ref<Finding>();
const detail = useResource<{ evidence?: { ruleName: string; suggestedFix: string; scanUuid: string } }>(
  () => 'findingDetail',
  () => ({ findingId: selected.value?.id }),
  () => ({}),
  () => !!selected.value
);
const history = usePages<Change>(
  () => 'findingHistory',
  () => ({ findingId: selected.value?.id }),
  () => demoEvents[selected.value!.id] || [],
  () => !!selected.value
);
const status = ref(''),
  owner = ref(''),
  comment = ref(''),
  until = ref(''),
  problem = ref(''),
  saving = ref(false);
const exception = computed(() => ['accepted', 'false_positive'].includes(status.value));
function edit(f: Finding) {
  selected.value = f;
  owner.value = f.assignee || '';
  status.value = '';
  comment.value = '';
  until.value = '';
  problem.value = '';
}
async function save() {
  const f = selected.value;
  if (!f || saving.value) return;
  const body = {
    revision: f.revision,
    assignee: owner.value.trim(),
    status: status.value || undefined,
    comment: comment.value.trim() || undefined,
    expiresAt: exception.value ? new Date(until.value).toISOString() : undefined
  };
  if (
    exception.value &&
    (Date.parse(until.value) <= Date.now() ||
      Date.parse(until.value) > Date.now() + 365 * 86400000 ||
      !body.comment)
  ) {
    problem.value = 'Give a reason and select an expiry within the next 365 days.';
    return;
  }
  saving.value = true;
  try {
    if (store.dataMode === 'mock') {
      demoReviews[f.id] = {
        ...f,
        assignee: body.assignee,
        status: body.status || f.status,
        revision: f.revision + 1,
        expiresAt: body.status ? body.expiresAt : f.expiresAt
      };
      (demoEvents[f.id] ??= []).push({
        actor: store.userSession.name,
        event: body.status || 'updated',
        comment: body.comment,
        createdAt: new Date().toISOString()
      });
    } else {
      await store.buildAuthenticatedClient().operation('reviewFinding', { findingId: f.id }, body);
      await queries.invalidateQueries({
        predicate: (q) =>
          ['listFindings', 'findingHistory', 'findingDetail', 'findingSummary'].includes(
            String(q.queryKey[2])
          )
      });
    }
    selected.value = undefined;
    store.announce('Finding updated');
  } catch (e) {
    problem.value =
      e instanceof ApiError && e.status === 409
        ? 'This finding changed. Close and reopen it before editing.'
        : String(e);
    if (e instanceof ApiError && e.status === 409) void retry();
  } finally {
    saving.value = false;
  }
}
</script>
<template>
  <AppShell>
    <div class="toolbar">
      <h1>Findings</h1>
      <RouterLink :to="{ path: '/reports', query: { ...args, type: 'findings' } }"
        >Export findings</RouterLink
      >
    </div>
    <section class="panel">
      <div class="toolbar">
        <label>Rule, file or repository<input v-model="search" type="search" maxlength="120" /></label>
        <label
          >Repository<input v-model.lazy.trim="filters.repo" maxlength="200" placeholder="org/repo"
        /></label>
        <label>Assignee<input v-model.lazy.trim="filters.assignee" maxlength="160" /></label>
        <label
          >Severity<select v-model="filters.severity">
            <option value="">Any</option>
            <option v-for="s in ['CRITICAL', 'HIGH', 'MEDIUM', 'LOW']" :key="s">{{ s }}</option>
          </select></label
        >
        <label
          >Status<select v-model="filters.status">
            <option value="">Any</option>
            <option
              v-for="s in ['active', 'open', 'in_progress', 'accepted', 'false_positive', 'resolved']"
              :key="s"
            >
              {{ s }}
            </option>
          </select></label
        >
      </div>
      <QueryState :busy="busy" :error="error" :empty="!data?.items.length" @retry="retry()" />
      <div class="scroll-table">
        <table class="records">
          <thead>
            <tr>
              <th>Rule</th>
              <th>Severity</th>
              <th>Repository &amp; location</th>
              <th>Owner</th>
              <th>Status</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="f in data?.items" :key="f.id">
              <td>
                <button @click="edit(f)">{{ f.ruleId }}</button>
              </td>
              <td>{{ f.severity }}</td>
              <td>{{ f.repository }}<br />{{ f.location }}</td>
              <td>{{ f.assignee || 'Unassigned' }}</td>
              <td>{{ f.status }}</td>
            </tr>
          </tbody>
        </table>
      </div>
      <CursorButtons :previous="previous" :next="next" :busy="busy" @back="back" @forward="forward" />
    </section>
    <BaseModal
      :open="!!selected"
      title-id="finding-title"
      max-width-class="max-w-2xl"
      @close="selected = undefined"
    >
      <section v-if="selected" class="panel drawer">
        <div class="toolbar">
          <h2 id="finding-title">{{ selected.ruleId }} · {{ selected.severity }}</h2>
          <button @click="selected = undefined">Close</button>
        </div>
        <p>{{ selected.repository }} · {{ selected.location }}</p>
        <p>{{ selected.suggestedFix }}</p>
        <QueryState :busy="detail.busy.value" :error="detail.error.value" @retry="detail.retry()" />
        <article v-if="detail.data.value?.evidence">
          <h3>{{ detail.data.value.evidence.ruleName }}</h3>
          <p>{{ detail.data.value.evidence.suggestedFix }}</p>
          <RouterLink
            :to="{
              path: '/sustainability',
              query: { repo: selected.repository, scan: detail.data.value.evidence.scanUuid }
            }"
            >Latest scan methodology</RouterLink
          >
        </article>
        <RouterLink :to="{ path: '/governance', query: { rule: selected.ruleId } }"
          >Rule guidance</RouterLink
        >
        <p>First seen {{ selected.firstSeen || '—' }} · Last seen {{ selected.lastSeen || '—' }}</p>
        <p v-if="selected.expiresAt">Exception expiry {{ selected.expiresAt }}</p>
        <form v-if="review && selected.status !== 'resolved'" class="stack" @submit.prevent="save">
          <label>Assign to<input v-model="owner" maxlength="160" /></label>
          <label
            >Disposition<select v-model="status">
              <option value="">Keep {{ selected.status }}</option>
              <option>open</option>
              <option>in_progress</option>
              <template v-if="exceptions"
                ><option>accepted</option>
                <option>false_positive</option></template
              >
            </select></label
          >
          <label v-if="exception">Expiry<input v-model="until" type="datetime-local" required /></label>
          <label>Comment<textarea v-model="comment" maxlength="2000" :required="exception" /></label>
          <p v-if="problem" role="alert">{{ problem }}</p>
          <button class="action" :disabled="saving">Save review</button>
        </form>
        <h3>History</h3>
        <QueryState
          :busy="history.busy.value"
          :error="history.error.value"
          :empty="!history.data.value?.items.length"
          @retry="history.retry()"
        />
        <p v-for="(h, i) in history.data.value?.items" :key="i">
          {{ h.createdAt }} · {{ h.actor }} · {{ h.event }} {{ h.comment }}
        </p>
        <CursorButtons
          :previous="history.previous.value"
          :next="history.next.value"
          @back="history.back"
          @forward="history.forward"
        />
      </section>
    </BaseModal>
  </AppShell>
</template>
