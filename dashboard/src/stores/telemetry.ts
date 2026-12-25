import { queries } from '@/api/cache';
import { computed, ref } from 'vue';
import { defineStore } from 'pinia';
import { type Coverage, createEcoscanApiClient } from '@/api/client';
import { getEnvConfig } from '@/config/env';
import { dataset, mockProfile } from '@/data/profiles';
import { buildDemoRepository, deriveOverviewFromState, summarizeDemoTeam } from '@/data/mockTelemetry';
import type {
  AuthCredentials,
  DataMode,
  OverviewSummary,
  RegisterPayload,
  RepositoryRecord,
  TeamMutationPayload,
  TeamSummary,
  UserSession
} from '@/types/telemetry';
const A11Y_STORAGE_KEY = 'ecoscan.a11yHighContrast';
const DEMO_SESSION = 'ecoscan.standalone';
function demoSession(): UserSession {
  return {
    name: 'John Doe', initials: 'JD', email: 'john.doe@acme.io',
    role: 'VP Engineering', organization: 'acme', authenticated: true
  };
}
const SESSION_STORAGE_KEY = 'ecoscan.session';

function guestSession(): UserSession {
  return {
    name: 'Guest User',
    initials: 'GU',
    email: '',
    role: 'Viewer',
    organization: 'acme',
    authenticated: false
  };
}

export const useTelemetryStore = defineStore('telemetry', () => {
  const env = getEnvConfig();
  const dataMode = ref<DataMode>(env.dataMode);
  const stitchDemo = computed(() => dataMode.value === 'mock' && mockProfile() === 'stitch');
  const seed = dataMode.value === 'mock' ? dataset(mockProfile()) : null;

  // Never load mock dummy rows into state when running against live API / empty DB
  const teams = ref<TeamSummary[]>(seed ? seed.teams : []);
  const repositories = ref<RepositoryRecord[]>(seed ? seed.repositories : []);
  const apiCoverage = ref<Coverage | null>(null);
  const coverage = computed<Coverage | null>(() => {
    if (dataMode.value === 'api') return apiCoverage.value;
    const total = repositories.value.length;
    const scanned = repositories.value.filter((r) => r.grade !== 'N/A').length;
    return {
      total,
      scanned,
      unscanned: total - scanned,
      coveragePercentage: total ? (scanned * 100) / total : null
    };
  });
  const apiOverview = ref<OverviewSummary | null>(null);
  const isLoading = ref(false);
  const lastError = ref<string | null>(null);

  const savedA11y =
    typeof window !== 'undefined' &&
    typeof window.localStorage?.getItem === 'function' &&
    window.localStorage.getItem(A11Y_STORAGE_KEY) === 'true';

  const highContrast = ref<boolean>(savedA11y);
  const srAnnouncement = ref<string>(
    savedA11y
      ? 'Accessibility mode enabled: low-glare colorblind-safe WCAG 2.2 AAA palette and screen reader summaries active.'
      : ''
  );

  // Purge tokens left by previous versions. Only the HttpOnly cookie survives reload.
  if (typeof window !== 'undefined') window.localStorage?.removeItem?.(SESSION_STORAGE_KEY);
  const userSession = ref<UserSession>(
    dataMode.value === 'mock' && window.sessionStorage.getItem(DEMO_SESSION) === 'active'
      ? demoSession()
      : guestSession()
  );

  const canManageTeams = computed(
    () =>
      dataMode.value === 'mock' ||
      (userSession.value.authenticated &&
        ['org_admin', 'team_lead', 'platform_admin'].includes(userSession.value.role))
  );

  const methodologyModalOpen = ref(false);
  const carbonChallengeModalOpen = ref(false);

  const overview = computed(() => {
    if (dataMode.value === 'api' && apiOverview.value) {
      return apiOverview.value;
    }
    const base =
      dataMode.value === 'mock'
        ? deriveOverviewFromState(teams.value, repositories.value)
        : deriveOverviewFromState([], []);
    if (dataMode.value === 'api' && userSession.value.organization) {
      return { ...base, organizationName: userSession.value.organization };
    }
    return base;
  });

  const topTeamsByScore = computed(() => [...teams.value].sort((a, b) => b.score - a.score).slice(0, 3));

  const topTeamsByLowestWaste = computed(() =>
    [...teams.value].sort((a, b) => a.avoidableWasteKwh - b.avoidableWasteKwh).slice(0, 3)
  );

  const availableLanguages = computed(() => {
    const set = new Set<string>();
    for (const r of repositories.value) {
      set.add(r.language);
    }
    return [...set].sort((a, b) => a.localeCompare(b));
  });

  function buildAuthenticatedClient() {
    return createEcoscanApiClient({
      getToken: () => userSession.value.accessToken,
      onUnauthorized: async () => {
        const refreshed = await refreshSessionTokens();
        return refreshed ? userSession.value.accessToken : undefined;
      }
    });
  }

  function applySession(next: UserSession) {
    userSession.value = {
      ...next,
      accessToken: next.accessToken ?? userSession.value.accessToken
    };
    delete userSession.value.refreshToken;
  }

  // Session generation prevents an outstanding refresh from undoing logout.
  let generation = 0;
  let refreshing: Promise<boolean> | undefined;
  function refreshSessionTokens(): Promise<boolean> {
    refreshing ??= refreshFromCookie().finally(() => {
      refreshing = undefined;
    });
    return refreshing;
  }

  async function refreshFromCookie(): Promise<boolean> {
    if (dataMode.value !== 'api') return false;
    const expected = generation;
    try {
      const bareClient = createEcoscanApiClient();
      const refreshed = await bareClient.refreshSession(userSession.value.refreshToken);
      if (expected !== generation) return false;
      applySession(refreshed);
      return true;
    } catch {
      if (expected !== generation) return false;
      userSession.value = guestSession();
      queries.clear();
      teams.value = [];
      repositories.value = [];
      apiOverview.value = null;
      apiCoverage.value = null;
      return false;
    }
  }

  function syncHighContrastBodyClass(active: boolean) {
    if (typeof document !== 'undefined') {
      document.body.classList.toggle('a11y-high-contrast', active);
    }
    if (typeof window !== 'undefined' && typeof window.localStorage?.setItem === 'function') {
      window.localStorage.setItem(A11Y_STORAGE_KEY, String(active));
    }
  }

  function setHighContrast(active: boolean) {
    highContrast.value = active;
    syncHighContrastBodyClass(active);
    srAnnouncement.value = active
      ? 'Accessibility mode turned ON: low-glare WCAG 2.2 AAA high-contrast mode active.'
      : 'Accessibility mode turned OFF.';
  }

  function toggleHighContrast() {
    setHighContrast(!highContrast.value);
  }

  function announce(message: string) {
    srAnnouncement.value = message;
  }

  function getTeamByNameOrId(nameOrId: string | number): TeamSummary | undefined {
    const raw = String(nameOrId);
    return (
      teams.value.find(
        (t) => String(t.id) === raw || t.slug === raw || t.name.toLowerCase() === raw.toLowerCase()
      ) ?? (dataMode.value === 'mock' ? teams.value[0] : undefined)
    );
  }

  function getRepositoriesForTeam(teamId: number): RepositoryRecord[] {
    return repositories.value.filter((r) => r.teamId === teamId);
  }

  function getRepositoryByName(repoName: string): RepositoryRecord | undefined {
    const decoded = repoName || (stitchDemo.value ? 'acme/payment-gateway' : '');
    return (
      repositories.value.find((r) => r.name.toLowerCase() === decoded.toLowerCase()) ??
      (dataMode.value === 'mock' ? repositories.value[0] : undefined)
    );
  }

  function saveDemoTeam(id: number, payload: TeamMutationPayload): TeamSummary {
    const owner = { ...payload, id };
    const affected = new Set([id]);
    const desired = new Map(payload.repos.map((repo) => [repo.name.toLowerCase(), repo]));
    const retained = repositories.value.filter(
      (repo) => repo.teamId !== id && !desired.has(repo.name.toLowerCase())
    );
    const attached = [...desired].map(([key, ref]) => {
      const existing = repositories.value.find((repo) => repo.name.toLowerCase() === key);
      if (existing) {
        affected.add(existing.teamId);
        return { ...existing, teamId: id, teamName: payload.name,
          language: ref.language || existing.language, url: ref.url || existing.url };
      }
      const repo = buildDemoRepository(owner, {
        name: ref.name, language: ref.language || 'Go', secondaryLanguage: 'SQL',
        repoType: 'Single Repo', cloudRegion: 'eu-north-1 (Stockholm)', pue: 1.09,
        score: 86.4, totalEnergyKwh: 1320, avoidableWasteKwh: 44, co2KgYr: 88.4,
        sciGPer1kReq: 0.96, sqaleEdrPct: 2.2, critical: 0, high: 1, medium: 3, low: 4
      });
      if (ref.url) repo.url = ref.url;
      return repo;
    });
    repositories.value = [...retained, ...attached];

    // Stitch's registration example includes an already owned repository.
    // Recalculate both owners when a service moves between teams.
    for (const teamId of affected) {
      const index = teams.value.findIndex((team) => team.id === teamId);
      const previous = teams.value[index];
      const fraction = previous?.co2EmissionsKgYr
        ? previous.co2SavedKgYr / previous.co2EmissionsKgYr
        : undefined;
      const updated = summarizeDemoTeam(
        teamId === id ? owner : previous!, getRepositoriesForTeam(teamId), fraction
      );
      if (previous) teams.value[index] = updated;
      else teams.value.push(updated);
    }
    return teams.value.find((team) => team.id === id)!;
  }

  function registerTeam(payload: TeamMutationPayload): TeamSummary {
    const nextId = teams.value.reduce((max, t) => Math.max(max, t.id), 0) + 1;
    const team = saveDemoTeam(nextId, payload);
    srAnnouncement.value = `Team ${team.name} registered with ${team.membersCount} members and ${team.reposCount} repositories.`;
    return team;
  }

  function updateTeam(teamId: number, payload: TeamMutationPayload): TeamSummary | null {
    if (!teams.value.some((team) => team.id === teamId)) return null;
    const team = saveDemoTeam(teamId, payload);
    srAnnouncement.value = `Team ${team.name} updated with ${team.membersCount} members and ${team.reposCount} repositories.`;
    return team;
  }

  async function registerTeamAsync(payload: TeamMutationPayload): Promise<TeamSummary> {
    if (dataMode.value !== 'api') {
      return registerTeam(payload);
    }
    const client = buildAuthenticatedClient();
    const created = await client.createTeam(payload);
    await queries.invalidateQueries({
      predicate: (q) =>
        ['listTeams', 'listRepositories', 'getLeaderboard', 'challenge', 'repositoryHealth'].includes(
          String(q.queryKey[2])
        )
    });
    srAnnouncement.value = `Team ${created.name} registered with ${created.membersCount} members and ${created.reposCount} repositories.`;
    return created;
  }

  async function updateTeamAsync(
    teamId: number,
    payload: TeamMutationPayload
  ): Promise<TeamSummary | null> {
    if (dataMode.value !== 'api') {
      return updateTeam(teamId, payload);
    }
    const client = buildAuthenticatedClient();
    const updated = await client.updateTeam(teamId, payload);
    await queries.invalidateQueries({
      predicate: (q) =>
        ['listTeams', 'listRepositories', 'getLeaderboard', 'challenge', 'repositoryHealth'].includes(
          String(q.queryKey[2])
        )
    });
    srAnnouncement.value = `Team ${updated.name} updated with ${updated.membersCount} members and ${updated.reposCount} repositories.`;
    return updated;
  }

  function signIn(credentials: AuthCredentials) {
    if (dataMode.value !== 'mock' || credentials.email !== 'admin' || credentials.password !== 'password') {
      throw new Error('Invalid username or password.');
    }
    window.sessionStorage.setItem(DEMO_SESSION, 'active');
    userSession.value = demoSession();
  }

  async function signInAsync(credentials: AuthCredentials): Promise<UserSession> {
    if (dataMode.value !== 'api') {
      signIn(credentials);
      return userSession.value;
    }
    const client = createEcoscanApiClient();
    const session = await client.login(credentials);
    applySession(session);
    queries.clear();
    return userSession.value;
  }

  async function registerAccountAsync(payload: RegisterPayload): Promise<UserSession> {
    if (dataMode.value !== 'api') {
      throw new Error('Account registration requires the Ecoscan API.');
    }
    const client = createEcoscanApiClient();
    const session = await client.register(payload);
    applySession(session);
    queries.clear();
    return userSession.value;
  }

  function signOut() {
    window.sessionStorage.removeItem(DEMO_SESSION);
    generation++;
    queries.clear();
    userSession.value = guestSession();
  }

  async function signOutAsync() {
    if (dataMode.value === 'mock') return signOut();
    generation++;
    await queries.cancelQueries();
    if (dataMode.value === 'api') {
      try {
        const client = buildAuthenticatedClient();
        await client.logout(userSession.value.refreshToken);
      } catch {
        // Ignore network errors when clearing local session
      }
      queries.clear();
      teams.value = [];
      repositories.value = [];
      apiOverview.value = null;
      apiCoverage.value = null;
    }
    userSession.value = guestSession();
  }

  const refreshedAt = ref(0);
  async function hydrateFromApiIfConfigured() {
    if (dataMode.value !== 'api') return;
    isLoading.value = true;
    lastError.value = null;
    try {
      const client = buildAuthenticatedClient();

      if (!userSession.value.authenticated && !(await refreshSessionTokens())) return;
      const identity = userSession.value.sessionId;
      const [overviewRes, coverageRes] = await Promise.all([
        client.getOverview(),
        client.getCoverage().catch(() => null)
      ]);
      if (!userSession.value.authenticated || userSession.value.sessionId !== identity) return;
      apiOverview.value = overviewRes;
      apiCoverage.value = coverageRes;
      refreshedAt.value = Date.now();
    } catch (err) {
      lastError.value = err instanceof Error ? err.message : 'Failed to load telemetry API';
      queries.clear();
      teams.value = [];
      repositories.value = [];
      apiOverview.value = null;
      apiCoverage.value = null;
    } finally {
      isLoading.value = false;
    }
  }

  async function fetchTeamDetailAsync(teamNameOrId: string | number) {
    if (dataMode.value !== 'api' || !userSession.value.authenticated) return;
    lastError.value = null;
    const identity = userSession.value.sessionId;
    try {
      const client = buildAuthenticatedClient();
      const detail = await client.getTeamDetail(teamNameOrId);
      if (!userSession.value.authenticated || identity !== userSession.value.sessionId) return;
      const tIdx = teams.value.findIndex((t) => t.id === detail.team.id);
      if (tIdx >= 0) teams.value[tIdx] = detail.team;
      else teams.value.push(detail.team);
      const merged = new Map(
        repositories.value
          .filter((r) => r.teamId !== detail.team.id)
          .map((repo) => [repo.name.toLowerCase(), repo])
      );
      for (const repo of detail.repositories) merged.set(repo.name.toLowerCase(), repo);
      repositories.value = Array.from(merged.values());
    } catch (err) {
      lastError.value = err instanceof Error ? err.message : 'Unable to load detail';
    }
  }

  async function fetchRepositoryDetailAsync(repoName: string) {
    if (dataMode.value !== 'api' || !userSession.value.authenticated || !repoName) return;
    try {
      const identity = userSession.value.sessionId;
      lastError.value = null;
      const client = buildAuthenticatedClient();
      const record = await client.getRepositoryDetail(repoName);
      if (!userSession.value.authenticated || identity !== userSession.value.sessionId) return;
      const rIdx = repositories.value.findIndex(
        (r) => r.name.toLowerCase() === record.name.toLowerCase()
      );
      if (rIdx >= 0) repositories.value[rIdx] = record;
      else repositories.value.push(record);
    } catch (err) {
      lastError.value = err instanceof Error ? err.message : 'Unable to load detail';
    }
  }

  function resetMockData() {
    if (dataMode.value !== 'mock') return;
    const fresh = dataset(mockProfile());
    teams.value = fresh.teams;
    repositories.value = fresh.repositories;
    dataMode.value = 'mock';
  }

  return {
    stitchDemo,
    refreshedAt,
    buildAuthenticatedClient,
    dataMode,
    teams,
    repositories,
    isLoading,
    lastError,
    highContrast,
    srAnnouncement,
    userSession,
    canManageTeams,
    methodologyModalOpen,
    carbonChallengeModalOpen,
    overview,
    coverage,
    topTeamsByScore,
    topTeamsByLowestWaste,
    availableLanguages,
    setHighContrast,
    toggleHighContrast,
    announce,
    getTeamByNameOrId,
    getRepositoriesForTeam,
    getRepositoryByName,
    registerTeam,
    updateTeam,
    registerTeamAsync,
    updateTeamAsync,
    signIn,
    signInAsync,
    registerAccountAsync,
    signOut,
    signOutAsync,
    refreshSessionTokens,
    hydrateFromApiIfConfigured,
    fetchTeamDetailAsync,
    fetchRepositoryDetailAsync,
    resetMockData
  };
});
