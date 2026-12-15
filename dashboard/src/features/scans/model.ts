import type { RepositoryRecord } from '@/types/telemetry';
export interface Scan {
  scanScope?: string;
  rulesetVersion?: string;
  rulePackVersion?: string;
  expectedPackVersion?: string;
  methodologyVersion?: string;
  promoted?: boolean;
  scanUuid: string;
  repository: string;
  gitBranch: string;
  gitCommit?: string;
  team: string;
  ecoScore: number;
  gate: string;
  totalIssues: number;
  recordedAt: string;
  observedAt?: string;
  co2KgYr: number;
  sciGPer1kReq: number;
  avoidableWasteKwh: number;
  gcpRegion: string;
}
export interface Branch {
  branch: string;
  scanUuid: string;
  observedAt: string;
  gate: string;
  default: boolean;
  score: number;
}
export interface Health {
  repository: string;
  observedAt?: string;
  status: string;
  gate: string;
  defaultBranch: string;
}
export interface Comparison {
  newlyAdded: number;
  resolvedIssues: number;
  prevScore: number;
  currScore: number;
  regression: boolean;
  previousScanUuid?: string;
}
export function demoScans(rows: RepositoryRecord[]) {
  return rows
    .filter((r) => r.grade !== 'N/A')
    .flatMap((r, i) =>
      [0, 1, 2].map((n) => ({
        repository: r.name,
        team: r.teamName,
        scanUuid: r.id + '-' + n,
        gitBranch: n === 1 ? 'feature/efficiency' : r.defaultBranch,
        gate: r.gate,
        ecoScore: n ? r.scanComparison.prevScore : r.score,
        totalIssues: n ? Math.max(0, r.openIssues - r.scanComparison.issuesDelta) : r.openIssues,
        recordedAt: new Date(Date.now() - ((i % 11) + n) * 86400000).toISOString(),
        co2KgYr: r.co2KgYr,
        sciGPer1kReq: r.sciGPer1kReq,
        avoidableWasteKwh: r.avoidableWasteKwh,
        gcpRegion: r.cloudRegion
      }))
    );
}
