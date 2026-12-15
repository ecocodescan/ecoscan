import { describe, expect, it, vi } from 'vitest';
import { ApiError, EcoScanApiClient } from '@/api/client';

describe('EcoScanApiClient', () => {
  it('fetches overview telemetry from configured base URL', async () => {
    const mockFetch = vi.fn().mockResolvedValue(
      new Response(JSON.stringify({ organizationName: 'acme', ecoScore: 86.2 }), {
        status: 200,
        headers: { 'Content-Type': 'application/json' }
      })
    );

    const client = new EcoScanApiClient({
      baseUrl: 'http://localhost:8080/',
      fetchImpl: mockFetch as unknown as typeof fetch
    });

    const overview = await client.getOverview();
    expect(overview.organizationName).toBe('acme');
    expect(overview.ecoScore).toBe(86.2);
    expect(mockFetch).toHaveBeenCalledWith(
      'http://localhost:8080/api/v1/overview',
      expect.objectContaining({
        headers: expect.objectContaining({ Accept: 'application/json' })
      })
    );
  });

  it('encodes repository lookup query parameters and throws typed ApiError on failure', async () => {
    const mockFetch = vi.fn().mockResolvedValue(
      new Response(JSON.stringify({ code: 'NOT_FOUND', message: 'Repository missing' }), {
        status: 404,
        headers: { 'Content-Type': 'application/json' }
      })
    );

    const client = new EcoScanApiClient({
      baseUrl: 'http://localhost:8080',
      fetchImpl: mockFetch as unknown as typeof fetch
    });

    await expect(client.getRepositoryDetail('acme/payment-gateway')).rejects.toThrowError(ApiError);
    expect(mockFetch).toHaveBeenCalledWith(
      'http://localhost:8080/api/v1/repositories/lookup?repo=acme%2Fpayment-gateway',
      expect.any(Object)
    );
  });

  it('builds query strings for team search and repository language filters', async () => {
    const mockFetch = vi.fn().mockImplementation(async () =>
      new Response(JSON.stringify({ items: [], total: 0 }), {
        status: 200,
        headers: { 'Content-Type': 'application/json' }
      })
    );

    const client = new EcoScanApiClient({
      baseUrl: 'http://localhost:8080',
      fetchImpl: mockFetch as unknown as typeof fetch
    });

    await client.getTeams({ search: 'Green FinOps' });
    await client.getRepositories({ search: 'gateway', language: 'Rust' });

    expect(mockFetch).toHaveBeenNthCalledWith(
      1,
      'http://localhost:8080/api/v1/teams?search=Green+FinOps',
      expect.any(Object)
    );
    expect(mockFetch).toHaveBeenNthCalledWith(
      2,
      'http://localhost:8080/api/v1/repositories?search=gateway&language=Rust',
      expect.any(Object)
    );
  });
});

it('continues the repository directory with a team-scoped cursor', async () => {
  const fetchImpl = vi.fn()
    .mockResolvedValueOnce(Response.json({team:{id:73},repositories:[{name:'a'}],repositoriesNextCursor:'next'}))
    .mockResolvedValueOnce(Response.json({items:[{name:'b'}],nextCursor:null}));
  const client = new EcoScanApiClient({baseUrl:'https://localhost', fetchImpl});
  expect((await client.getTeamDetail(73)).repositories.map(repo => repo.name)).toEqual(['a','b']);
  expect(fetchImpl.mock.calls[1]?.[0]).toContain('team_id=73&cursor=next&limit=500');
});
