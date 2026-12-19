import { describe, expect, it, vi } from 'vitest';
import { dataset, profiles, type Profile } from '@/data/profiles';
import { compare, estimate } from '@/features/impact/sci';
import { csv, csvCell } from '@/features/reports/export';
import { EcoScanApiClient } from '@/api/client';
import { operations } from '@/api/operations';
import catalog from '@/data/catalog.json';
import meta from '@/data/ruleMetadata.json';

describe('workspace', () => {
  for (const name of Object.keys(profiles) as Profile[])
    it('generates ' + name + ' with unique ownership', () => {
      const { teams, repositories } = dataset(name);
      expect([teams.length, repositories.length]).toEqual(profiles[name]);
      expect(new Set(repositories.map((r) => r.name)).size).toBe(repositories.length);
      const ids = new Set(teams.map((t) => t.id));
      expect(repositories.every((r) => ids.has(r.teamId))).toBe(true);
      expect(teams.reduce((sum, t) => sum + t.reposCount, 0)).toBe(repositories.length);
    });
  it('reconciles the Stitch team totals, findings and waste with their repositories', () => {
    const { teams, repositories } = dataset('stitch');
    for (const team of teams) {
      const owned = repositories.filter((r) => r.teamId === team.id);
      expect(owned).toHaveLength(team.reposCount);
      expect(owned.every((r) => r.gate === 'PASSED')).toBe(team.gate === 'PASSED');
      expect(owned.reduce((n, r) => n + r.openIssues, 0)).toBe(team.severity.total);
      expect(owned.reduce((n, r) => n + r.avoidableWasteKwh, 0)).toBe(team.avoidableWasteKwh);
    }
    for (const repo of repositories) {
      expect(repo.findings).toHaveLength(repo.severity.total);
      expect(repo.topOffendingFiles.reduce((n, f) => n + f.issues, 0)).toBe(repo.openIssues);
      expect(repo.topOffendingRules.reduce((n, r) => n + r.count, 0)).toBe(repo.openIssues);
      const counts = repo.topOffendingRules.map((rule) => rule.count);
      expect(counts).toEqual([...counts].sort((a, b) => b - a));
      expect(repo.avoidableWasteKwh).toBeLessThan(repo.totalEnergyKwh);
      expect(repo.trends.energy.year.at(-1)).toBe(repo.avoidableWasteKwh);
    }
  });
  it('distinguishes entries from IDs', () => {
    expect(catalog).toHaveLength(meta.entries);
    expect(new Set(catalog.map((r) => r.id)).size).toBe(meta.ids);
    expect(catalog.some((r) => r.id === 'CRJVM-INDEX')).toBe(true);
  });
  it('includes embodied carbon and normalizes requests', () => {
    const input = { energyKwh: 2, gridGPerKwh: 100, embodiedG: 20, requests: 2000 };
    expect(estimate(input).sciGPer1kReq).toBe(110);
    expect(compare(input, { ...input, energyKwh: 1 }).deltaGPer1kReq).toBe(-50);
    expect(() => estimate({ ...input, requests: 0 })).toThrow();
    expect(() => estimate({ ...input, energyKwh: NaN })).toThrow();
  });
  it.each(['=SUM(A1)', ' +1', '-1', '@foo', '\tx'])('escapes spreadsheet formula %s', (value) => {
    expect(csvCell(value).startsWith('"\'')).toBe(true);
  });
  it('retains numeric signs and CSV quoting', () => {
    expect(csv([{ file: 'a,"b"', delta: -1 }])).toBe('"file","delta"\r\n"a,""b""","-1"');
  });
  it('sends protected review fields as a JSON body', async () => {
    const fetchImpl = vi.fn(async (_url: string, _init?: RequestInit) =>
      Response.json({ id: 2, revision: 4 })
    );
    const api = new EcoScanApiClient({
      baseUrl: '/gateway',
      getToken: () => 'example',
      fetchImpl: fetchImpl as unknown as typeof fetch
    });
    await api.operation('reviewFinding', { findingId: 2 }, { revision: 3, assignee: 'engineering' });
    expect(fetchImpl).toHaveBeenCalledWith(
      '/gateway/api/v1/findings/2',
      expect.objectContaining({ method: 'PATCH', body: '{"revision":3,"assignee":"engineering"}' })
    );
    expect(() => api.operation('revokeKey', { keyId: '..' })).toThrow();
    expect(operations.challenge[0]).toBe('GET');
  });
});
