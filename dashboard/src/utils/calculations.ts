import type {
  EcoGrade,
  QualityGatePolicy,
  QualityGateStatus,
  RealWorldImpact,
  SeverityBreakdown
} from '@/types/telemetry';

export const ELECTRICITY_RATE_USD_PER_KWH = 0.13;
export const RESIDENTIAL_KWH_PER_HOME_YR = 1095;
export const EPA_G_CO2_PER_MILE = 404;
export const MATURE_TREE_KG_CO2_YR = 21.8;

/** Compute Eco-Score letter grade aligned with Ecoscan rubric. */
export function computeEcoGrade(score: number): EcoGrade {
  if (score >= 95) return 'A+';
  if (score >= 85) return 'A';
  if (score >= 75) return 'B';
  if (score >= 60) return 'C';
  return score >= 40 ? 'D' : 'F';
}

/** Evaluate Quality Gate conditions against repository metrics. */
export function evaluateQualityGate(
  score: number,
  sciGPer1kReq: number,
  criticalIssues: number,
  sqaleEdrPct: number
): QualityGatePolicy {
  const minScorePassed = score >= 80;
  const maxSciPassed = sciGPer1kReq <= 1.5;
  const criticalPassed = criticalIssues === 0;
  const sqalePassed = sqaleEdrPct <= 5.0;

  const passedConditions = [minScorePassed, maxSciPassed, criticalPassed, sqalePassed].filter(
    Boolean
  ).length;

  return {
    passed: passedConditions === 4,
    passedConditions,
    totalConditions: 4,
    minScore: { actual: Number(score.toFixed(1)), threshold: 80.0, passed: minScorePassed },
    maxSci: { actual: Number(sciGPer1kReq.toFixed(2)), threshold: 1.5, passed: maxSciPassed },
    criticalIssues: { actual: criticalIssues, threshold: 0, passed: criticalPassed },
    maxSqaleEdr: { actual: Number(sqaleEdrPct.toFixed(1)), threshold: 5.0, passed: sqalePassed }
  };
}

export function deriveGateStatus(policy: QualityGatePolicy): QualityGateStatus {
  return policy.passed ? 'PASSED' : 'FAILED';
}

/** Calculate annual electricity cost waste in USD from kWh. */
export function calculateWasteCostUsd(kwh: number): number {
  return Math.round(kwh * ELECTRICITY_RATE_USD_PER_KWH);
}

/** Translate kWh savings and CO2 emissions into EPA / CCF real-world equivalents. */
export function calculateRealWorldImpact(
  energySavedKwh: number,
  co2KgYr: number,
  vcpuHoursSaved: number,
  cloudRegionNote = 'CCF PUE 1.14 + Graviton'
): RealWorldImpact {
  const homesPoweredYr = Number((energySavedKwh / RESIDENTIAL_KWH_PER_HOME_YR).toFixed(1));
  const passengerMilesOffset = Math.round((co2KgYr * 1000) / EPA_G_CO2_PER_MILE);
  const matureTreesNeeded = Math.max(1, Math.round(co2KgYr / MATURE_TREE_KG_CO2_YR));

  return {
    homesPoweredYr,
    energySavedKwh: Math.round(energySavedKwh),
    passengerMilesOffset,
    matureTreesNeeded,
    vcpuHoursSaved: Math.round(vcpuHoursSaved),
    cloudRegionNote
  };
}

/** Compute severity percentages summing accurately for donut displays. */
export function computeSeverityPercentages(sev: SeverityBreakdown): {
  criticalPct: string;
  highPct: string;
  mediumPct: string;
  lowPct: string;
} {
  if (sev.total <= 0) {
    return { criticalPct: '0.0%', highPct: '0.0%', mediumPct: '0.0%', lowPct: '0.0%' };
  }
  const fmt = (count: number) => `${((count / sev.total) * 100).toFixed(1)}%`;
  return {
    criticalPct: fmt(sev.critical),
    highPct: fmt(sev.high),
    mediumPct: fmt(sev.medium),
    lowPct: fmt(sev.low)
  };
}

/** Generate compact ellipsis pagination sequence matching Stitch UI. */
export function buildPaginationItems(currentPage: number, totalPages: number): Array<number | '...'> {
  if (totalPages <= 1) return [1];
  if (totalPages <= 4) {
    return Array.from({ length: totalPages }, (_, i) => i + 1);
  }
  if (currentPage <= 2) {
    return [1, 2, '...', totalPages];
  }
  if (currentPage >= totalPages - 1) {
    return [1, '...', totalPages - 1, totalPages];
  }
  return [1, '...', currentPage, '...', totalPages];
}

export function formatEnergyCost(kwh: number, usd: number): string {
  return `${kwh.toLocaleString('en-US')} kWh · $${usd.toLocaleString('en-US')}`;
}

export function slugifyTeamName(name: string): string {
  return encodeURIComponent(name);
}

export function extractInitials(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) return 'JD';
  if (parts.length === 1) return parts[0]!.slice(0, 2).toUpperCase();
  return `${parts[0]![0] ?? ''}${parts[parts.length - 1]![0] ?? ''}`.toUpperCase();
}
