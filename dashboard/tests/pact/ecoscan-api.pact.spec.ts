import path from 'node:path';
import { MatchersV3, PactV3 } from '@pact-foundation/pact';
import { describe, expect, it } from 'vitest';
import { EcoscanApiClient } from '@/api/client';
import { buildSeedDataset, deriveOverviewFromState } from '@/data/mockTelemetry';

const { like, eachLike, decimal, integer, string, boolean } = MatchersV3;

const provider = new PactV3({
  consumer: 'EcoscanDashboard',
  provider: 'EcoscanAPI',
  dir: path.resolve(process.cwd(), 'pacts'),
  logLevel: 'warn'
});

const protectedHeaders = { Accept: 'application/json', Authorization: 'Bearer pact-example' };
const jsonHeaders = { 'Content-Type': 'application/json' };
const signedInClient = (baseUrl: string) =>
  new EcoscanApiClient({
    baseUrl,
    getToken: () => 'pact-example'
  });

const seed = buildSeedDataset();
const sampleOverview = deriveOverviewFromState(seed.teams, seed.repositories);
const sampleTeam = seed.teams[0]!;
const sampleRepo = seed.repositories[0]!;

const teamMatcherBody = () => ({
  id: integer(sampleTeam.id),
  slug: string(sampleTeam.slug),
  name: string(sampleTeam.name),
  lead: string(sampleTeam.lead),
  confluenceUrl: string(sampleTeam.confluenceUrl),
  languages: eachLike('Go'),
  members: eachLike(sampleTeam.members[0]!),
  membersCount: integer(sampleTeam.membersCount),
  reposCount: integer(sampleTeam.reposCount),
  score: decimal(sampleTeam.score),
  grade: string(sampleTeam.grade),
  gate: string(sampleTeam.gate),
  avoidableWasteKwh: integer(sampleTeam.avoidableWasteKwh),
  wasteCostUsd: integer(sampleTeam.wasteCostUsd),
  co2SavedKgYr: integer(sampleTeam.co2SavedKgYr),
  co2EmissionsKgYr: decimal(sampleTeam.co2EmissionsKgYr),
  sciGPer1kReq: decimal(sampleTeam.sciGPer1kReq),
  sqaleEdrPct: decimal(sampleTeam.sqaleEdrPct),
  severity: like(sampleTeam.severity),
  trends: like(sampleTeam.trends),
  realWorldImpact: like(sampleTeam.realWorldImpact)
});

const repoMatcherBody = () => ({
  id: string(sampleRepo.id),
  name: string(sampleRepo.name),
  teamId: integer(sampleRepo.teamId),
  teamName: string(sampleRepo.teamName),
  url: string(sampleRepo.url),
  language: string(sampleRepo.language),
  secondaryLanguage: string(sampleRepo.secondaryLanguage),
  repoType: string(sampleRepo.repoType),
  defaultBranch: string(sampleRepo.defaultBranch),
  cloudRegion: string(sampleRepo.cloudRegion),
  pue: decimal(sampleRepo.pue),
  score: decimal(sampleRepo.score),
  grade: string(sampleRepo.grade),
  gate: string(sampleRepo.gate),
  totalEnergyKwh: integer(sampleRepo.totalEnergyKwh),
  avoidableWasteKwh: integer(sampleRepo.avoidableWasteKwh),
  wasteCostUsd: integer(sampleRepo.wasteCostUsd),
  co2KgYr: decimal(sampleRepo.co2KgYr),
  sciGPer1kReq: decimal(sampleRepo.sciGPer1kReq),
  sqaleEdrPct: decimal(sampleRepo.sqaleEdrPct),
  openIssues: integer(sampleRepo.openIssues),
  severity: like(sampleRepo.severity),
  trends: like(sampleRepo.trends),
  realWorldImpact: like(sampleRepo.realWorldImpact),
  qualityGatePolicy: like(sampleRepo.qualityGatePolicy),
  scanComparison: like(sampleRepo.scanComparison),
  topOffendingFiles: eachLike(sampleRepo.topOffendingFiles[0]!),
  topOffendingRules: eachLike(sampleRepo.topOffendingRules[0]!),
  findings: eachLike(sampleRepo.findings[0]!)
});

describe('Ecoscan Web -> Ecoscan API Pact Contracts', () => {
  it('GET /api/v1/overview returns organization KPIs, impact, severity, and trends', async () => {
    provider
      .given('organization telemetry metrics exist')
      .uponReceiving('a request for organization overview telemetry')
      .withRequest({
        method: 'GET',
        path: '/api/v1/overview',
        headers: protectedHeaders
      })
      .willRespondWith({
        status: 200,
        headers: { 'Content-Type': 'application/json' },
        body: {
          organizationName: string(sampleOverview.organizationName),
          ecoScore: decimal(sampleOverview.ecoScore),
          grade: string(sampleOverview.grade),
          avoidableWasteKwh: integer(sampleOverview.avoidableWasteKwh),
          wasteCostUsd: integer(sampleOverview.wasteCostUsd),
          co2EmissionsKgYr: integer(sampleOverview.co2EmissionsKgYr),
          sciGPer1kReq: decimal(sampleOverview.sciGPer1kReq),
          teamsCount: integer(sampleOverview.teamsCount),
          reposCount: integer(sampleOverview.reposCount),
          passedGatesCount: integer(sampleOverview.passedGatesCount),
          qualityGatePassRate: decimal(sampleOverview.qualityGatePassRate),
          realWorldImpact: like(sampleOverview.realWorldImpact),
          severity: like(sampleOverview.severity),
          trends: like(sampleOverview.trends)
        }
      });

    await provider.executeTest(async (mockServer) => {
      const client = signedInClient(mockServer.url);
      const res = await client.getOverview();
      expect(res.organizationName).toBe('acme');
      expect(res.teamsCount).toBeGreaterThanOrEqual(1);
    });
  });

  it('GET /api/v1/teams returns agile teams list with sustainability stats', async () => {
    provider
      .given('at least 25 agile engineering teams exist')
      .uponReceiving('a request to list all teams')
      .withRequest({
        method: 'GET',
        path: '/api/v1/teams',
        headers: protectedHeaders
      })
      .willRespondWith({
        status: 200,
        headers: { 'Content-Type': 'application/json' },
        body: {
          items: eachLike(teamMatcherBody()),
          total: integer(seed.teams.length)
        }
      });

    await provider.executeTest(async (mockServer) => {
      const client = signedInClient(mockServer.url);
      const res = await client.getTeams();
      expect(res.items.length).toBeGreaterThan(0);
      expect(res.items[0]!.name).toBeTruthy();
    });
  });

  it('GET /api/v1/teams/1 returns team detail and owned repositories', async () => {
    provider
      .given('team 1 exists with repositories')
      .uponReceiving('a request for team 1 detail')
      .withRequest({
        method: 'GET',
        path: '/api/v1/teams/1',
        headers: protectedHeaders
      })
      .willRespondWith({
        status: 200,
        headers: { 'Content-Type': 'application/json' },
        body: {
          team: teamMatcherBody(),
          repositories: eachLike(repoMatcherBody())
        }
      });

    await provider.executeTest(async (mockServer) => {
      const client = signedInClient(mockServer.url);
      const res = await client.getTeamDetail(1);
      expect(res.team.id).toBe(1);
      expect(res.repositories.length).toBeGreaterThan(0);
    });
  });

  it('POST /api/v1/teams registers a new team and returns created summary', async () => {
    const mutationPayload = {
      name: 'Cloud Security Guild',
      lead: 'Elena Vance',
      confluenceUrl: 'https://acme.atlassian.net/wiki/spaces/SEC/pages/4041',
      languages: ['Go', 'Rust'],
      members: [{ id: 'm-1', name: 'Elena Vance', email: 'elena@acme.io', role: 'Staff Engineer' }],
      repos: [
        {
          name: 'acme/zero-trust-proxy',
          url: 'https://github.com/acme/zero-trust-proxy',
          language: 'Go'
        }
      ]
    };

    provider
      .given('team registration is permitted')
      .uponReceiving('a request to register a new engineering team')
      .withRequest({
        method: 'POST',
        path: '/api/v1/teams',
        headers: {
          ...protectedHeaders,
          'Content-Type': 'application/json'
        },
        body: like(mutationPayload)
      })
      .willRespondWith({
        status: 201,
        headers: { 'Content-Type': 'application/json' },
        body: {
          ...teamMatcherBody(),
          id: integer(29),
          slug: string('Cloud%20Security%20Guild'),
          name: string('Cloud Security Guild'),
          lead: string('Elena Vance'),
          membersCount: integer(1),
          reposCount: integer(1)
        }
      });

    await provider.executeTest(async (mockServer) => {
      const client = signedInClient(mockServer.url);
      const created = await client.createTeam(mutationPayload);
      expect(created.name).toBe('Cloud Security Guild');
      expect(created.gate).toBe('PASSED');
    });
  });

  it('PUT /api/v1/teams/1 updates an existing team configuration', async () => {
    const updatePayload = {
      name: 'Green FinOps Squad',
      lead: "Liam O'Connor",
      confluenceUrl: sampleTeam.confluenceUrl,
      languages: ['Go', 'Rust', 'TypeScript'],
      members: sampleTeam.members,
      repos: [
        {
          name: sampleRepo.name,
          url: sampleRepo.url,
          language: sampleRepo.language
        }
      ]
    };

    provider
      .given('team 1 exists for update')
      .uponReceiving('a request to update team 1')
      .withRequest({
        method: 'PUT',
        path: '/api/v1/teams/1',
        headers: {
          ...protectedHeaders,
          'Content-Type': 'application/json'
        },
        body: like(updatePayload)
      })
      .willRespondWith({
        status: 200,
        headers: { 'Content-Type': 'application/json' },
        body: teamMatcherBody()
      });

    await provider.executeTest(async (mockServer) => {
      const client = signedInClient(mockServer.url);
      const updated = await client.updateTeam(1, updatePayload);
      expect(updated.id).toBe(1);
    });
  });

  it('GET /api/v1/repositories returns repositories directory', async () => {
    provider
      .given('tracked repositories exist')
      .uponReceiving('a request to list repositories')
      .withRequest({
        method: 'GET',
        path: '/api/v1/repositories',
        headers: protectedHeaders
      })
      .willRespondWith({
        status: 200,
        headers: { 'Content-Type': 'application/json' },
        body: {
          items: eachLike(repoMatcherBody()),
          total: integer(seed.repositories.length)
        }
      });

    await provider.executeTest(async (mockServer) => {
      const client = signedInClient(mockServer.url);
      const res = await client.getRepositories();
      expect(res.items.length).toBeGreaterThan(0);
    });
  });

  it('GET /api/v1/repositories/lookup returns repository telemetry and Quality Gate policy', async () => {
    provider
      .given('repository acme/carbon-telemetry-ingest exists')
      .uponReceiving('a request to look up a repository detail by name')
      .withRequest({
        method: 'GET',
        path: '/api/v1/repositories/lookup',
        query: { repo: sampleRepo.name },
        headers: protectedHeaders
      })
      .willRespondWith({
        status: 200,
        headers: { 'Content-Type': 'application/json' },
        body: repoMatcherBody()
      });

    await provider.executeTest(async (mockServer) => {
      const client = signedInClient(mockServer.url);
      const repo = await client.getRepositoryDetail(sampleRepo.name);
      expect(repo.name).toBe(sampleRepo.name);
      expect(repo.qualityGatePolicy.totalConditions).toBe(4);
    });
  });

  it('GET /api/v1/leaderboard returns ranked teams list', async () => {
    provider
      .given('ranked leaderboard teams exist')
      .uponReceiving('a request for leaderboard rankings')
      .withRequest({
        method: 'GET',
        path: '/api/v1/leaderboard',
        headers: protectedHeaders
      })
      .willRespondWith({
        status: 200,
        headers: { 'Content-Type': 'application/json' },
        body: {
          items: eachLike(teamMatcherBody()),
          total: integer(seed.teams.length)
        }
      });

    await provider.executeTest(async (mockServer) => {
      const client = signedInClient(mockServer.url);
      const res = await client.getLeaderboard();
      expect(res.items.length).toBeGreaterThan(0);
    });
  });

  it('POST /api/v1/auth/login returns authenticated user session', async () => {
    provider
      .given('valid user credentials exist')
      .uponReceiving('a request to authenticate a user')
      .withRequest({
        method: 'POST',
        path: '/api/v1/auth/login',
        headers: {
          Accept: 'application/json',
          'Content-Type': 'application/json'
        },
        body: {
          email: 'john.doe@acme.io',
          password: 'EcoscanSecure2026'
        }
      })
      .willRespondWith({
        status: 200,
        headers: { 'Content-Type': 'application/json' },
        body: {
          name: string('John Doe'),
          initials: string('JD'),
          email: string('john.doe@acme.io'),
          role: string('VP Engineering'),
          organization: string('acme'),
          authenticated: boolean(true)
        }
      });

    await provider.executeTest(async (mockServer) => {
      const client = new EcoscanApiClient({ baseUrl: mockServer.url });
      const session = await client.login({
        email: 'john.doe@acme.io',
        password: 'EcoscanSecure2026'
      });
      expect(session.authenticated).toBe(true);
      expect(session.initials).toBe('JD');
    });
  });

  it('POST /api/v1/auth/register creates account and returns session', async () => {
    const regPayload = {
      fullName: 'Marcus Chen',
      email: 'marcus.chen@acme.io',
      organization: 'acme-corp',
      role: 'Team Lead',
      password: 'EcoscanPassword2026'
    };

    provider
      .given('account registration is enabled')
      .uponReceiving('a request to register a new user account')
      .withRequest({
        method: 'POST',
        path: '/api/v1/auth/register',
        headers: {
          Accept: 'application/json',
          'Content-Type': 'application/json'
        },
        body: like(regPayload)
      })
      .willRespondWith({
        status: 201,
        headers: { 'Content-Type': 'application/json' },
        body: {
          name: string('Marcus Chen'),
          initials: string('MC'),
          email: string('marcus.chen@acme.io'),
          role: string('Team Lead'),
          organization: string('acme-corp'),
          authenticated: boolean(true)
        }
      });

    await provider.executeTest(async (mockServer) => {
      const client = new EcoscanApiClient({ baseUrl: mockServer.url });
      const session = await client.register(regPayload);
      expect(session.authenticated).toBe(true);
      expect(session.name).toBe('Marcus Chen');
    });
  });

  it('sends the current token when fetching the next page of teams', async () => {
    provider
      .given('no more matching teams exist')
      .uponReceiving('a teams query with a cursor, search and limit')
      .withRequest({
        method: 'GET',
        path: '/api/v1/teams',
        headers: protectedHeaders,
        query: { search: 'QA', limit: '10', cursor: 'eyJzY29yZSI6OTAsImlkIjozfQ' }
      })
      .willRespondWith({ status: 200, headers: jsonHeaders, body: { items: [], total: 0 } });
    await provider.executeTest(async ({ url }) => {
      const page = await signedInClient(url).getTeams({
        search: 'QA',
        limit: 10,
        cursor: 'eyJzY29yZSI6OTAsImlkIjozfQ'
      });
      expect(page.items).toEqual([]);
      expect(page.nextCursor).toBeUndefined();
    });
  });

  it('propagates a revoked session as a typed authorization error', async () => {
    provider
      .given('a previously valid session has been revoked')
      .uponReceiving('an authenticated session check with a revoked session')
      .withRequest({ method: 'GET', path: '/api/v1/auth/me', headers: protectedHeaders })
      .willRespondWith({
        status: 401,
        headers: jsonHeaders,
        body: { code: 'UNAUTHORIZED', status: 401, message: string('Session revoked') }
      });
    await provider.executeTest(async ({ url }) => {
      await expect(signedInClient(url).getCurrentSession()).rejects.toMatchObject({
        status: 401,
        code: 'UNAUTHORIZED'
      });
    });
  });

  it('refreshes via the cookie without exposing the refresh credential in JSON', async () => {
    provider
      .given('a refresh cookie is active')
      .uponReceiving('a session rotation without an inline refresh token')
      .withRequest({ method: 'POST', path: '/api/v1/auth/refresh', headers: jsonHeaders, body: {} })
      .willRespondWith({
        status: 200,
        headers: jsonHeaders,
        body: {
          name: 'Test User',
          initials: 'TU',
          email: 'qa@example.org',
          role: 'developer',
          organization: 'acme',
          authenticated: true,
          accessToken: string('new-example')
        }
      });
    await provider.executeTest(async ({ url }) => {
      const session = await new EcoscanApiClient({
        baseUrl: url,
        credentials: 'include'
      }).refreshSession();
      expect(session.accessToken).toBeTruthy();
      expect(session.refreshToken).toBeUndefined();
    });
  });

  it('sends an authenticated logout and reads the acknowledgement', async () => {
    provider
      .given('a session is active')
      .uponReceiving('a logout for the current user')
      .withRequest({
        method: 'POST',
        path: '/api/v1/auth/logout',
        headers: { ...protectedHeaders, ...jsonHeaders },
        body: {}
      })
      .willRespondWith({ status: 200, headers: jsonHeaders, body: { loggedOut: true } });
    await provider.executeTest(async ({ url }) => {
      expect((await signedInClient(url).logout()).loggedOut).toBe(true);
    });
  });
});

it('reads default branch coverage for an authenticated dashboard', async () => {
  provider
    .given('three of four repositories have a default branch scan')
    .uponReceiving('a coverage summary')
    .withRequest({ method: 'GET', path: '/api/v1/repositories/coverage', headers: protectedHeaders })
    .willRespondWith({
      status: 200,
      headers: jsonHeaders,
      body: {
        scanned: integer(3),
        total: integer(4),
        unscanned: integer(1),
        coveragePercentage: 75
      }
    });
  await provider.executeTest(async ({ url }) => {
    expect((await signedInClient(url).getCoverage()).coveragePercentage).toBe(75);
  });
});

describe('Dashboard operational contracts', () => {
  const examples = [
    [
      'listFindings',
      'findings',
      { items: [{ id: 1, ruleId: 'ES-RS-04', status: 'open', revision: 1 }], nextAfter: null }
    ],
    [
      'repositoryHealth',
      'repositories/health',
      { items: [{ id: 1, status: 'current' }], nextAfter: null }
    ],
    ['unscannedRepositories', 'repositories/unscanned', { items: [], nextAfter: null }],
    ['staleRepositories', 'repositories/stale', { items: [], nextAfter: null }],
    [
      'targetProgress',
      'targets/progress',
      { target: null, annualKwh: 21, annualKg: 2, unmodeled: 1, remainingKg: null, remainingKwh: null }
    ],
    ['getTarget', 'targets', { config: null }],
    ['getRules', 'rules', { config: { version: '1', ruleIds: ['ES-VUE-04'] } }],
    ['effectivePolicy', 'policies', { config: { minScore: 80, maxSci: 1.5, maxEdr: 5 } }],
    ['challenge', 'leaderboard/challenge', { items: [{ id: 2, place: 1, name: 'Web', value: 93 }] }],
    ['listMeasurements', 'measurements', { items: [], nextAfter: null }],
    ['listApiKeys', 'auth/api-keys', { items: [] }],
    ['listAuditEvents', 'audit-events', { items: [] }],
    ['recentJobs', 'scan-jobs', { jobs: [] }],
    ['listScans', 'scans', { items: [] }]
  ] as const;
  for (const [operation, path, body] of examples)
    it('reads ' + operation, async () => {
      provider
        .given('an authenticated organization member with sufficient permissions')
        .uponReceiving('dashboard read ' + operation)
        .withRequest({ method: 'GET', path: '/api/v1/' + path, headers: protectedHeaders })
        .willRespondWith({ status: 200, headers: jsonHeaders, body: JSON.parse(JSON.stringify(body)) });
      await provider.executeTest(async (server) => {
        expect(await signedInClient(server.url).operation(operation)).toEqual(body);
      });
    });
});
