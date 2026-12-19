import { createPinia, setActivePinia } from 'pinia';
import { beforeEach, describe, expect, it } from 'vitest';
import { useTelemetryStore } from '@/stores/telemetry';

describe('useTelemetryStore', () => {
  beforeEach(() => {
    setActivePinia(createPinia());
    document.body.classList.remove('a11y-high-contrast');
    window.localStorage.clear();
    window.sessionStorage.clear();
  });

  it('initializes in mock mode with the supplied directory and overview samples', () => {
    const store = useTelemetryStore();
    expect(store.dataMode).toBe('mock');
    expect(store.teams.length).toBe(32);
    expect(store.overview.teamsCount).toBe(32);
    expect(store.topTeamsByScore).toHaveLength(3);
    expect(store.topTeamsByLowestWaste).toHaveLength(3);
  });

  it('shows editing actions only for authorized live roles or the demo', () => {
    const store = useTelemetryStore();
    expect(store.canManageTeams).toBe(true);
    store.signIn({ email: 'admin', password: 'password' });
    store.dataMode = 'api';
    for (const role of ['developer', 'security_auditor', 'ci_scanner', 'unknown']) {
      store.userSession.role = role;
      expect(store.canManageTeams).toBe(false);
    }
    for (const role of ['org_admin', 'platform_admin', 'team_lead']) {
      store.userSession.role = role;
      expect(store.canManageTeams).toBe(true);
    }
    store.userSession.authenticated = false;
    expect(store.canManageTeams).toBe(false);
  });

  it('registers a new team and reflects its repos in overview counts', () => {
    const store = useTelemetryStore();
    const initialTeams = store.teams.length;
    const initialRepos = store.repositories.length;

    const created = store.registerTeam({
      name: 'Quantum Observability',
      lead: 'Elena Vance',
      confluenceUrl: 'https://acme.atlassian.net/wiki/spaces/QOBS/pages/991',
      languages: ['Go', 'Rust'],
      members: [
        { id: 'm1', name: 'Elena Vance', email: 'elena@acme.io', role: 'Staff Engineer' },
        { id: 'm2', name: 'Kai Patel', email: 'kai@acme.io', role: 'Platform SRE' }
      ],
      repos: [
        {
          name: 'acme/quantum-ebpf-collector',
          url: 'https://github.com/acme/quantum-ebpf-collector',
          language: 'Rust'
        }
      ]
    });

    expect(created.name).toBe('Quantum Observability');
    expect(store.teams.length).toBe(initialTeams + 1);
    expect(store.repositories.length).toBe(initialRepos + 1);
    expect(store.overview.teamsCount).toBe(initialTeams + 1);
    expect(store.getRepositoryByName('acme/quantum-ebpf-collector')?.teamName).toBe(
      'Quantum Observability'
    );
  });

  it('keeps one owner and recomputes both teams when a repository moves', () => {
    const store = useTelemetryStore();
    const repo = store.getRepositoryByName('acme/carbon-sdk')!;
    const original = store.getTeamByNameOrId(repo.teamId)!;
    const before = store.overview;
    const created = store.registerTeam({
      name: 'Carbon SDK', lead: 'Maya Lin', members: [], languages: [repo.language],
      confluenceUrl: '', repos: [{ name: repo.name, language: repo.language, url: repo.url }]
    });
    const after = store.getTeamByNameOrId(original.id)!;
    expect(after.reposCount).toBe(original.reposCount - 1);
    expect(created.severity.total).toBe(repo.openIssues);
    expect(after.severity.total + created.severity.total).toBe(original.severity.total);
    expect(after.avoidableWasteKwh + created.avoidableWasteKwh).toBe(original.avoidableWasteKwh);
    expect(store.overview.reposCount).toBe(before.reposCount);
    expect(store.overview.avoidableWasteKwh).toBe(before.avoidableWasteKwh);
  });

  it('updates an existing team configuration', () => {
    const store = useTelemetryStore();
    const first = store.teams[0]!;
    const updated = store.updateTeam(first.id, {
      name: 'Green FinOps Core',
      lead: 'Maya Lin',
      confluenceUrl: first.confluenceUrl,
      languages: ['Go', 'Rust', 'Python'],
      members: first.members,
      repos: [
        {
          name: 'acme/carbon-telemetry-ingest',
          url: 'https://github.com/acme/carbon-telemetry-ingest',
          language: 'Go'
        }
      ]
    });

    expect(updated?.name).toBe('Green FinOps Core');
    expect(updated?.lead).toBe('Maya Lin');
    expect(store.getTeamByNameOrId(first.id)?.name).toBe('Green FinOps Core');
  });

  it('toggles WCAG 2.2 high-contrast mode and updates live-region announcement', () => {
    const store = useTelemetryStore();
    expect(store.highContrast).toBe(false);

    store.toggleHighContrast();
    expect(store.highContrast).toBe(true);
    expect(document.body.classList.contains('a11y-high-contrast')).toBe(true);
    expect(store.srAnnouncement).toContain('ON');

    store.toggleHighContrast();
    expect(store.highContrast).toBe(false);
    expect(document.body.classList.contains('a11y-high-contrast')).toBe(false);
    expect(store.srAnnouncement).toContain('OFF');
  });

  it('requires the standalone credentials, remembers the tab and clears it on logout', async () => {
    const store = useTelemetryStore();
    expect(store.userSession.authenticated).toBe(false);
    await expect(store.signInAsync({ email: 'admin', password: 'wrong' })).rejects.toThrow();
    await expect(store.signInAsync({ email: 'someone', password: 'password' })).rejects.toThrow();
    await expect(store.registerAccountAsync({
      fullName: 'Marcus Chen', email: 'marcus@acme.io', organization: 'acme',
      role: 'Developer', password: 'password123456'
    })).rejects.toThrow();
    expect(store.userSession.authenticated).toBe(false);
    await store.signInAsync({ email: 'admin', password: 'password' });
    expect(store.userSession.name).toBe('John Doe');
    expect(JSON.stringify(sessionStorage)).not.toContain('password');
    setActivePinia(createPinia());
    const restored = useTelemetryStore();
    expect(restored.userSession.authenticated).toBe(true);
    await restored.signOutAsync();
    setActivePinia(createPinia());
    expect(useTelemetryStore().userSession.authenticated).toBe(false);
  });

  it('starts empty in api mode with no dummy data and purges legacy session tokens', () => {
    window.localStorage.setItem(
      'ecoscan.session',
      JSON.stringify({
        name: 'Elena Vance',
        initials: 'EV',
        email: 'elena@hsbc.com',
        role: 'VP Engineering',
        organization: 'hsbc',
        authenticated: true,
        accessToken: 'eyJ.token.sig'
      })
    );
    window.__ECOSCAN_ENV__ = {
      VITE_DATA_MODE: 'api',
      VITE_ENABLE_MOCK_FALLBACK: 'false'
    };
    setActivePinia(createPinia());
    const store = useTelemetryStore();

    expect(store.dataMode).toBe('api');
    expect(store.teams).toHaveLength(0);
    expect(store.repositories).toHaveLength(0);
    expect(store.userSession.authenticated).toBe(false);
    expect(window.localStorage.getItem('ecoscan.session')).toBeNull();
    store.resetMockData();
    expect(store.dataMode).toBe('api');
    expect(store.repositories).toHaveLength(0);

    delete window.__ECOSCAN_ENV__;
  });
});
