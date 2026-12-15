import { createPinia, setActivePinia } from 'pinia';
import { beforeEach, describe, expect, it } from 'vitest';
import { useTelemetryStore } from '@/stores/telemetry';

describe('useTelemetryStore', () => {
  beforeEach(() => {
    setActivePinia(createPinia());
    document.body.classList.remove('a11y-high-contrast');
    window.localStorage.clear();
  });

  it('initializes in mock mode with 28 teams and updates overview reactively', () => {
    const store = useTelemetryStore();
    expect(store.dataMode).toBe('mock');
    expect(store.teams.length).toBe(28);
    expect(store.overview.teamsCount).toBe(28);
    expect(store.topTeamsByScore).toHaveLength(3);
    expect(store.topTeamsByLowestWaste).toHaveLength(3);
  });

  it('shows editing actions only for authorized live roles or the demo', () => {
    const store = useTelemetryStore();
    expect(store.canManageTeams).toBe(true);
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

  it('handles signIn, registerAccount, and signOut flows', () => {
    const store = useTelemetryStore();
    store.signOut();
    expect(store.userSession.authenticated).toBe(false);

    store.signIn({ email: 'maya.lin@greenops.io', password: 'secret' });
    expect(store.userSession.authenticated).toBe(true);
    expect(store.userSession.name).toBe('Maya Lin');
    expect(store.userSession.initials).toBe('ML');
    expect(store.userSession.organization).toBe('greenops');

    store.registerAccount({
      fullName: 'Marcus Chen',
      email: 'marcus@acme.io',
      organization: 'acme-cloud',
      role: 'Team Lead',
      password: 'password123456'
    });
    expect(store.userSession.name).toBe('Marcus Chen');
    expect(store.userSession.organization).toBe('acme-cloud');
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
