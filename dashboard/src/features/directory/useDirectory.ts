import { computed, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import type { PaginatedResponse } from '@/api/client';
import { useDebounced, useResource } from '@/api/queries';
import type { RepositoryRecord, TeamSummary } from '@/types/telemetry';

interface DirectoryTotals {
  avgScore: number;
  passed: number;
  repositories: number;
  members: number;
  issues: number;
  wasteKwh: number;
  co2SavedKgYr: number | null;
}
type DirectoryPage<T> = PaginatedResponse<T> & { totals?: DirectoryTotals };
type Row = TeamSummary | RepositoryRecord;
type Operation = 'listTeams' | 'listRepositories' | 'getLeaderboard';

export function useDirectory<T extends Row>(
  operation: Operation,
  localRows: () => T[]
) {
  const route = useRoute();
  const router = useRouter();
  const ranking = operation === 'getLeaderboard';
  const repos = operation === 'listRepositories';
  const perPage = [25, 50, 100].includes(Number(route.query.size)) ? Number(route.query.size) : 10;
  const currentPage = ref(Math.max(1, Math.min(10000, Math.trunc(Number(route.query.page) || 1))));
  const searchQuery = ref(String(route.query.search || ''));
  const term = useDebounced(searchQuery);
  const languageFilter = ref(String(route.query.language || 'ALL'));
  const gateFilter = ref(String(route.query.gate || 'ALL'));
  const gradeFilter = ref(String(route.query.grade || 'ALL'));
  const teamId = computed(() => repos ? Number(route.query.team) || undefined : undefined);
  const sortKey = ref(String(route.query.sort || 'score'));
  const sortDir = ref(sortKey.value === 'waste' || sortKey.value === 'name' ? 'asc' : 'desc');
  const offset = computed(() => (currentPage.value - 1) * perPage);

  // Small directories can use all column sorts locally. Keep large API
  // directories bounded and never count a partial page as an organization.
  const initial = useResource<DirectoryPage<T>>(
    () => operation,
    () => ({ limit: 100, offset: 0, sort: 'score' }),
    () => ({ items: localRows(), total: localRows().length })
  );
  const rows = computed(() => initial.data.value?.items ?? []);
  const total = computed(() => initial.data.value?.total ?? 0);
  const totals = computed(() => initial.data.value?.totals);
  const partial = computed(() => rows.value.length < total.value);
  const params = computed(() => ({
    search: term.value || undefined,
    language: repos && languageFilter.value !== 'ALL' ? languageFilter.value : undefined,
    team_id: teamId.value,
    gate: gateFilter.value === 'ALL' ? undefined : gateFilter.value,
    grade: ranking && gradeFilter.value !== 'ALL' ? gradeFilter.value : undefined,
    sort: remoteSort(sortKey.value, sortDir.value),
    offset: offset.value,
    limit: perPage
  }));
  const remote = computed(() => {
    const p = params.value;
    return partial.value && Boolean(p.search || p.team_id || p.grade || p.gate || p.language ||
      p.sort !== 'score' || p.offset > 0 && p.offset + perPage > rows.value.length);
  });
  const page = useResource<DirectoryPage<T>>(
    () => operation, () => params.value, () => ({ items: [], total: 0 }), () => remote.value
  );
  const active = computed(() => remote.value ? page : initial);
  const busy = computed(() => active.value.busy.value);
  const error = computed(() => active.value.error.value);
  const retry = () => active.value.retry();

  const filtered = computed(() => {
    if (partial.value) return rows.value;
    const q = searchQuery.value.trim().toLowerCase();
    const selected = rows.value.filter((r) => {
      if (ranking && (r.gate === 'PENDING' || r.grade === 'N/A')) return false;
      if (gateFilter.value !== 'ALL' && r.gate !== gateFilter.value) return false;
      if (ranking && gradeFilter.value !== 'ALL' &&
        !(gradeFilter.value === 'CD' ? r.score < 75 : gradeFilter.value === 'A' ? r.score >= 85 : r.grade === gradeFilter.value)) return false;
      if ('teamId' in r) {
        if (teamId.value && r.teamId !== teamId.value) return false;
        if (languageFilter.value !== 'ALL' && r.language.toLowerCase() !== languageFilter.value.toLowerCase()) return false;
        return !q || [r.name, r.teamName, r.language].some((v) => v.toLowerCase().includes(q));
      }
      return !q || [r.name, r.lead].some((v) => v.toLowerCase().includes(q));
    });
    const value = (row: T) => {
      if (sortKey.value === 'waste') return row.avoidableWasteKwh;
      if (sortKey.value === 'issues') return row.severity.total;
      return Number(row[sortKey.value as keyof T]) || 0;
    };
    return selected.sort((a, b) => sortKey.value === 'name'
      ? a.name.localeCompare(b.name)
      : (value(a) - value(b)) * (sortDir.value === 'asc' ? 1 : -1));
  });
  const items = computed(() => remote.value ? page.data.value?.items ?? []
    : filtered.value.slice(offset.value, offset.value + perPage));
  const matches = computed(() => remote.value ? page.data.value?.total ?? 0
    : partial.value ? total.value : filtered.value.length);

  watch([matches, busy, error], () => {
    if (!busy.value && !error.value) {
      currentPage.value = Math.min(currentPage.value, Math.max(1, Math.ceil(matches.value / perPage)));
    }
  }, { immediate: true });
  watch(currentPage, (number) => {
    if (route.query.size || route.query.page || partial.value) {
      void router.replace({ query: { ...route.query, page: number > 1 ? String(number) : undefined } });
    }
  });

  // Keep the existing implicit directions for score, waste and issues.
  function remoteSort(key: string, direction: string) {
    switch (key) {
      case 'waste':
      case 'wasteCostUsd':
      case 'avoidableWasteKwh': return direction === 'asc' ? 'waste' : 'wastedesc';
      case 'issues':
      case 'openIssues': return direction === 'desc' ? 'issues' : 'issuesasc';
      case 'membersCount': return 'members' + direction;
      case 'reposCount': return 'repos' + direction;
      case 'co2KgYr':
      case 'co2EmissionsKgYr': return 'carbon' + direction;
      case 'co2SavedKgYr': return 'saved' + direction;
      case 'name': return 'name';
      default: return direction === 'desc' ? 'score' : 'scoreasc';
    }
  }
  function toggleSort(key: string) {
    if (sortKey.value === key) {
      sortDir.value = sortDir.value === 'desc' ? 'asc' : 'desc';
    } else {
      sortKey.value = key;
      sortDir.value = ranking && remoteSort(key, 'asc') === 'waste' ? 'asc' : 'desc';
    }
    currentPage.value = 1;
  }
  function ariaSort(key: string): 'ascending' | 'descending' | 'none' {
    if (sortKey.value !== key) return 'none';
    return sortDir.value === 'asc' ? 'ascending' : 'descending';
  }
  function sortIcon(key: string) {
    const sort = ariaSort(key);
    return sort === 'none' ? 'unfold_more' : sort === 'ascending' ? 'arrow_upward' : 'arrow_downward';
  }
  return {
    rows, total, totals, partial: computed(() => partial.value && !totals.value), searchQuery, languageFilter, gateFilter, gradeFilter,
    items, matches, currentPage, perPage, toggleSort, ariaSort, sortIcon, busy, error, retry
  };
}
