import { describe, expect, it } from 'vitest';
import { buildSeedDataset, deriveOverviewFromState } from '@/data/mockTelemetry';

describe('mockTelemetry seed dataset', () => {
  it('provides at least 25 modern agile teams with consistent repository telemetry', () => {
    const { teams, repositories } = buildSeedDataset();

    expect(teams.length).toBeGreaterThanOrEqual(25);
    expect(repositories.length).toBeGreaterThanOrEqual(50);

    const uniqueTeamNames = new Set(teams.map((t) => t.name));
    expect(uniqueTeamNames.size).toBe(teams.length);

    for (const repo of repositories) {
      const sum =
        repo.severity.critical +
        repo.severity.high +
        repo.severity.medium +
        repo.severity.low;
      expect(sum).toBe(repo.openIssues);
      expect(repo.severity.total).toBe(repo.openIssues);
      expect(repo.findings.length).toBe(repo.openIssues);
      expect(repo.topOffendingFiles.length).toBeGreaterThanOrEqual(5);
      expect(repo.topOffendingRules.length).toBeGreaterThanOrEqual(5);
      expect(repo.trends.score.wow.length).toBe(4);
      expect(repo.trends.score.qtr.length).toBe(4);
      expect(repo.trends.score.year.length).toBe(12);
    }

    const overview = deriveOverviewFromState(teams, repositories);
    expect(overview.teamsCount).toBe(teams.length);
    expect(overview.reposCount).toBe(repositories.length);
    expect(overview.ecoScore).toBeGreaterThan(70);
    expect(overview.ecoScore).toBeLessThan(95);
    expect(overview.severity.total).toBe(
      overview.severity.critical +
        overview.severity.high +
        overview.severity.medium +
        overview.severity.low
    );
  });
});
