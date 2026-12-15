import { queries } from '@/api/cache';
import { computed, ref } from 'vue';
import { defineStore } from 'pinia';
import { type Coverage, createEcoScanApiClient } from '@/api/client';
import { getEnvConfig } from '@/config/env';
import { dataset, mockProfile } from '@/data/profiles';
import { deriveOverviewFromState } from '@/data/mockTelemetry';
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
import {
  calculateRealWorldImpact,
  calculateWasteCostUsd,
  computeEcoGrade,
  deriveGateStatus,
  evaluateQualityGate,
  extractInitials
} from '@/utils/calculations';

const A11Y_STORAGE_KEY = 'ecoscan.a11yHighContrast';
const SESSION_STORAGE_KEY = 'ecoscan.session';

const EMPTY_TRENDS = {
  score: { wow: [0, 0, 0, 0], qtr: [0, 0, 0, 0], year: Array(12).fill(0) as number[] },
  energy: { wow: [0, 0, 0, 0], qtr: [0, 0, 0, 0], year: Array(12).fill(0) as number[] },
  co2: { wow: [0, 0, 0, 0], qtr: [0, 0, 0, 0], year: Array(12).fill(0) as number[] },
  sci: { wow: [0, 0, 0, 0], qtr: [0, 0, 0, 0], year: Array(12).fill(0) as number[] }
};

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
    dataMode.value === 'mock'
      ? {
          name: 'John Doe',
          initials: 'JD',
          email: 'john.doe@acme.io',
          role: 'VP Engineering',
          organization: 'acme',
          authenticated: true
        }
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
    return createEcoScanApiClient({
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
      const bareClient = createEcoScanApiClient();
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
    const decoded = repoName;
    return (
      repositories.value.find((r) => r.name.toLowerCase() === decoded.toLowerCase()) ??
      (dataMode.value === 'mock' ? repositories.value[0] : undefined)
    );
  }

  function createRepoRecordFromReference(
    teamId: number,
    teamName: string,
    refRepo: { name: string; url: string; language: string },
    baseScore = 85.4
  ): RepositoryRecord {
    const wasteKwh = 44;
    const totalEnergyKwh = 1320;
    const co2KgYr = 88.4;
    const sci = 0.96;
    const edr = 2.2;
    const policy = evaluateQualityGate(baseScore, sci, 0, edr);
    const gate = deriveGateStatus(policy);
    const templateRepo = repositories.value[0];

    return {
      id: refRepo.name,
      name: refRepo.name,
      teamId,
      teamName,
      url: refRepo.url || `https://github.com/${refRepo.name}`,
      language: refRepo.language || 'Go',
      secondaryLanguage: 'SQL',
      repoType: 'Single Repo',
      defaultBranch: 'main',
      cloudRegion: 'us-west-2 (Oregon)',
      pue: 1.14,
      score: baseScore,
      grade: computeEcoGrade(baseScore),
      gate,
      totalEnergyKwh,
      avoidableWasteKwh: wasteKwh,
      wasteCostUsd: calculateWasteCostUsd(wasteKwh),
      co2KgYr,
      sciGPer1kReq: sci,
      sqaleEdrPct: edr,
      openIssues: templateRepo ? 8 : 0,
      severity: templateRepo
        ? { critical: 0, high: 2, medium: 4, low: 2, total: 8 }
        : { critical: 0, high: 0, medium: 0, low: 0, total: 0 },
      trends: templateRepo?.trends ?? EMPTY_TRENDS,
      realWorldImpact: calculateRealWorldImpact(
        Math.round(totalEnergyKwh * 0.16),
        co2KgYr * 2.1,
        totalEnergyKwh * 1.9
      ),
      qualityGatePolicy: policy,
      scanComparison: templateRepo
        ? { ...templateRepo.scanComparison, currScore: baseScore, totalIssues: 8 }
        : {
            cacheHitPct: 92,
            totalIssues: 0,
            issuesDelta: 0,
            resolvedIssues: 0,
            newlyAdded: 0,
            filesChanged: 0,
            filesReanalyzed: 0,
            energyImpactKwh: 0,
            co2ImpactKg: 0,
            prevScore: baseScore,
            currScore: baseScore,
            sqaleEdrPct: edr,
            sqaleGrade: computeEcoGrade(baseScore)
          },
      topOffendingFiles: templateRepo?.topOffendingFiles ?? [],
      topOffendingRules: templateRepo?.topOffendingRules ?? [],
      findings: templateRepo?.findings.slice(0, 8) ?? []
    };
  }

  function registerTeam(payload: TeamMutationPayload): TeamSummary {
    const nextId = teams.value.reduce((max, t) => Math.max(max, t.id), 0) + 1;
    const baseScore = 86.4;
    const attachedRepos = payload.repos.map((r) => {
      const existing = repositories.value.find(
        (repo) => repo.name.toLowerCase() === r.name.toLowerCase()
      );
      if (existing) {
        existing.teamId = nextId;
        existing.teamName = payload.name;
        existing.language = r.language || existing.language;
        existing.url = r.url || existing.url;
        return existing;
      }
      const created = createRepoRecordFromReference(nextId, payload.name, r, baseScore);
      repositories.value.push(created);
      return created;
    });

    const totalWaste = attachedRepos.reduce((acc, r) => acc + r.avoidableWasteKwh, 0) || 44;
    const totalCo2 = Number(attachedRepos.reduce((acc, r) => acc + r.co2KgYr, 0).toFixed(1)) || 88.4;
    const avgScore = attachedRepos.length
      ? Number((attachedRepos.reduce((acc, r) => acc + r.score, 0) / attachedRepos.length).toFixed(1))
      : baseScore;

    const newTeam: TeamSummary = {
      id: nextId,
      slug: encodeURIComponent(payload.name),
      name: payload.name,
      lead: payload.lead,
      confluenceUrl: payload.confluenceUrl,
      languages: [...payload.languages],
      members: payload.members.map((m) => ({ ...m })),
      membersCount: payload.members.length,
      reposCount: attachedRepos.length,
      score: avgScore,
      grade: computeEcoGrade(avgScore),
      gate: attachedRepos.every((r) => r.gate === 'PASSED') ? 'PASSED' : 'FAILED',
      avoidableWasteKwh: totalWaste,
      wasteCostUsd: calculateWasteCostUsd(totalWaste),
      co2SavedKgYr: Math.round(totalCo2 * 3.8),
      co2EmissionsKgYr: totalCo2,
      sciGPer1kReq: attachedRepos.length
        ? Number(
            (attachedRepos.reduce((acc, r) => acc + r.sciGPer1kReq, 0) / attachedRepos.length).toFixed(2)
          )
        : 0.96,
      sqaleEdrPct: 2.2,
      severity: attachedRepos.reduce(
        (acc, r) => ({
          critical: acc.critical + r.severity.critical,
          high: acc.high + r.severity.high,
          medium: acc.medium + r.severity.medium,
          low: acc.low + r.severity.low,
          total: acc.total + r.severity.total
        }),
        { critical: 0, high: 0, medium: 0, low: 0, total: 0 }
      ),
      trends: teams.value[0]?.trends ?? EMPTY_TRENDS,
      realWorldImpact: calculateRealWorldImpact(totalWaste * 5, totalCo2 * 2.2, totalWaste * 42)
    };

    teams.value.push(newTeam);
    srAnnouncement.value = `Team ${newTeam.name} registered with ${newTeam.membersCount} members and ${newTeam.reposCount} repositories.`;
    return newTeam;
  }

  function updateTeam(teamId: number, payload: TeamMutationPayload): TeamSummary | null {
    const idx = teams.value.findIndex((t) => t.id === teamId);
    if (idx === -1) return null;
    const existing = teams.value[idx]!;

    const desiredRepoNames = new Set(payload.repos.map((r) => r.name.toLowerCase()));
    repositories.value = repositories.value.filter(
      (r) => r.teamId !== teamId || desiredRepoNames.has(r.name.toLowerCase())
    );

    const teamRepos: RepositoryRecord[] = [];
    for (const refRepo of payload.repos) {
      const found = repositories.value.find((r) => r.name.toLowerCase() === refRepo.name.toLowerCase());
      if (found) {
        found.teamId = teamId;
        found.teamName = payload.name;
        found.language = refRepo.language || found.language;
        found.url = refRepo.url || found.url;
        teamRepos.push(found);
      } else {
        const created = createRepoRecordFromReference(teamId, payload.name, refRepo, existing.score);
        repositories.value.push(created);
        teamRepos.push(created);
      }
    }

    const totalWaste = teamRepos.reduce((acc, r) => acc + r.avoidableWasteKwh, 0);
    const totalCo2 = Number(teamRepos.reduce((acc, r) => acc + r.co2KgYr, 0).toFixed(1));
    const avgScore = teamRepos.length
      ? Number((teamRepos.reduce((acc, r) => acc + r.score, 0) / teamRepos.length).toFixed(1))
      : existing.score;

    const updated: TeamSummary = {
      ...existing,
      name: payload.name,
      slug: encodeURIComponent(payload.name),
      lead: payload.lead,
      confluenceUrl: payload.confluenceUrl,
      languages: [...payload.languages],
      members: payload.members.map((m) => ({ ...m })),
      membersCount: payload.members.length,
      reposCount: teamRepos.length,
      score: avgScore,
      grade: computeEcoGrade(avgScore),
      gate: teamRepos.every((r) => r.gate === 'PASSED') ? 'PASSED' : 'FAILED',
      avoidableWasteKwh: totalWaste,
      wasteCostUsd: calculateWasteCostUsd(totalWaste),
      co2EmissionsKgYr: totalCo2
    };

    teams.value[idx] = updated;
    srAnnouncement.value = `Team ${updated.name} updated with ${updated.membersCount} members and ${updated.reposCount} repositories.`;
    return updated;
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
    const localPart = credentials.email.split('@')[0] || 'john.doe';
    const prettyName = localPart
      .split(/[._-]+/)
      .filter(Boolean)
      .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
      .join(' ');
    const org = credentials.email.split('@')[1]?.split('.')[0] || 'acme';
    userSession.value = {
      name: prettyName || 'John Doe',
      initials: extractInitials(prettyName || 'John Doe'),
      email: credentials.email,
      role: 'VP Engineering',
      organization: org,
      authenticated: true
    };
  }

  async function signInAsync(credentials: AuthCredentials): Promise<UserSession> {
    if (dataMode.value !== 'api') {
      signIn(credentials);
      return userSession.value;
    }
    const client = createEcoScanApiClient();
    const session = await client.login(credentials);
    applySession(session);
    queries.clear();
    return userSession.value;
  }

  function registerAccount(payload: RegisterPayload) {
    userSession.value = {
      name: payload.fullName,
      initials: extractInitials(payload.fullName),
      email: payload.email,
      role: payload.role,
      organization: payload.organization,
      authenticated: true
    };
  }

  async function registerAccountAsync(payload: RegisterPayload): Promise<UserSession> {
    if (dataMode.value !== 'api') {
      registerAccount(payload);
      return userSession.value;
    }
    const client = createEcoScanApiClient();
    const session = await client.register(payload);
    applySession(session);
    queries.clear();
    return userSession.value;
  }

  function signOut() {
    generation++;
    queries.clear();
    userSession.value = guestSession();
  }

  async function signOutAsync() {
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
    registerAccount,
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
