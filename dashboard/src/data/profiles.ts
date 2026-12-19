import { stitchDataset } from './stitch';
import { buildSeedDataset } from './mockTelemetry';
import type { RepositoryRecord, TeamSummary } from '@/types/telemetry';
import { computeEcoGrade, calculateWasteCostUsd } from '@/utils/calculations';
export const profiles = {
  empty: [0, 0],
  small: [5, 10],
  demo: [25, 50],
  standard: [28, 61],
  stitch: [32, 69],
  enterprise: [1000, 10000],
  stress: [2000, 25000]
} as const;
export type Profile = keyof typeof profiles;
export function mockProfile(): Profile {
  const value =
    typeof window === 'undefined'
      ? 'stitch'
      : (window.__ECOSCAN_ENV__?.VITE_MOCK_PROFILE ?? import.meta.env.VITE_MOCK_PROFILE ?? 'stitch');
  return Object.hasOwn(profiles, value) ? (value as Profile) : 'stitch';
}
export function dataset(profile: Profile) {
  if (profile === 'stitch') return stitchDataset();
  const teams: TeamSummary[] = [],
    repositories: RepositoryRecord[] = [];
  if (profile === 'empty') return { teams, repositories };
  const seed = buildSeedDataset();
  if (profile === 'standard') return seed;
  const [count, total] = profiles[profile];
  // Reuse immutable evidence and time-series templates. Only summary rows scale with fleet size.
  const large = count >= 1000,
    activeTeams = large ? count - 1 : count;
  for (let i = 0; i < count; i++) {
    const t = seed.teams[i % seed.teams.length]!;
    const teamName = large ? t.name + ' ' + (i + 1) : t.name;
    const rows: RepositoryRecord[] = [];
    const amount =
      i >= activeTeams ? 0 : Math.floor(total / activeTeams) + Number(i < total % activeTeams);
    for (let j = 0; j < amount; j++) {
      const n = repositories.length,
        source = seed.repositories[n % seed.repositories.length]!;
      const name = large ? source.name + '-' + (n + 1) : source.name;
      const row = {
        ...source,
        id: name,
        name,
        teamName,
        teamId: i + 1,
        url: 'https://github.com/' + name
      };
      if (large && n % 23 === 0) {
        row.grade = 'N/A';
        row.gate = 'PENDING';
        row.score = 0;
        row.co2KgYr =
          row.totalEnergyKwh =
          row.avoidableWasteKwh =
          row.wasteCostUsd =
          row.openIssues =
          row.sciGPer1kReq =
            0;
        row.findings = [];
        row.topOffendingRules = [];
        row.topOffendingFiles = [];
        row.severity = { critical: 0, high: 0, medium: 0, low: 0, total: 0 };
      } else if (large && n % 29 === 0) {
        row.gate = 'PENDING';
        row.sciGPer1kReq = 0;
      }
      if (large && n === 1 && row.findings.length) {
        const sample = row.findings[0]!;
        row.findings = Array.from({ length: 2500 }, (_, k) => ({
          ...sample,
          id: 'large-' + k,
          location: 'src/component-' + k + '.ts:1:1',
          severity: 'LOW' as const
        }));
        row.openIssues = 2500;
        row.severity = { critical: 0, high: 0, medium: 0, low: 2500, total: 2500 };
      }
      rows.push(row);
      repositories.push(row);
    }
    const scanned = rows.filter((r) => r.grade !== 'N/A');
    const sum = (f: (r: RepositoryRecord) => number) => scanned.reduce((n, r) => n + f(r), 0);
    const score = Number((sum((r) => r.score) / (scanned.length || 1)).toFixed(1));
    const waste = sum((r) => r.avoidableWasteKwh);
    teams.push({
      ...t,
      id: i + 1,
      name: teamName,
      slug: encodeURIComponent(teamName),
      reposCount: amount,
      score,
      grade: scanned.length ? computeEcoGrade(score) : 'N/A',
      gate:
        !amount || rows.some((r) => r.gate === 'PENDING')
          ? 'PENDING'
          : rows.some((r) => r.gate === 'FAILED')
            ? 'FAILED'
            : 'PASSED',
      avoidableWasteKwh: waste,
      wasteCostUsd: calculateWasteCostUsd(waste),
      co2EmissionsKgYr: sum((r) => r.co2KgYr),
      sciGPer1kReq: sum((r) => r.sciGPer1kReq) / (scanned.length || 1),
      severity: {
        critical: sum((r) => r.severity.critical),
        high: sum((r) => r.severity.high),
        medium: sum((r) => r.severity.medium),
        low: sum((r) => r.severity.low),
        total: sum((r) => r.openIssues)
      }
    });
  }
  return { teams, repositories };
}
