import { describe, expect, it } from 'vitest';
import {
  buildPaginationItems,
  calculateRealWorldImpact,
  calculateWasteCostUsd,
  computeEcoGrade,
  computeSeverityPercentages,
  deriveGateStatus,
  evaluateQualityGate,
  extractInitials,
  formatEnergyCost
} from '@/utils/calculations';

describe('calculations utilities', () => {
  it('computes Eco-Score letter grades accurately', () => {
    expect(computeEcoGrade(94.1)).toBe('A');
    expect(computeEcoGrade(85)).toBe('A');
    expect(computeEcoGrade(84.9)).toBe('B');
    expect(computeEcoGrade(75)).toBe('B');
    expect(computeEcoGrade(70.5)).toBe('C');
    expect(computeEcoGrade(64.9)).toBe('C');
    expect(computeEcoGrade(95)).toBe('A+');
    expect(computeEcoGrade(39.9)).toBe('F');
  });

  it('evaluates Quality Gate conditions and derives PASSED/FAILED status', () => {
    const passing = evaluateQualityGate(89.6, 0.94, 0, 1.8);
    expect(passing.passed).toBe(true);
    expect(passing.passedConditions).toBe(4);
    expect(deriveGateStatus(passing)).toBe('PASSED');

    const failing = evaluateQualityGate(74.2, 2.64, 2, 6.4);
    expect(failing.passed).toBe(false);
    expect(failing.passedConditions).toBe(0);
    expect(deriveGateStatus(failing)).toBe('FAILED');

    const partial = evaluateQualityGate(81.0, 1.62, 0, 4.2);
    expect(partial.passed).toBe(false);
    expect(partial.passedConditions).toBe(3);
    expect(partial.maxSci.passed).toBe(false);
  });

  it('calculates waste cost and EPA real-world impact equivalents', () => {
    expect(calculateWasteCostUsd(120)).toBe(16);
    expect(calculateWasteCostUsd(3840)).toBe(499);

    const impact = calculateRealWorldImpact(2190, 218, 4200);
    expect(impact.homesPoweredYr).toBe(2.0);
    expect(impact.passengerMilesOffset).toBe(Math.round((218 * 1000) / 404));
    expect(impact.matureTreesNeeded).toBe(10);
    expect(impact.vcpuHoursSaved).toBe(4200);
  });

  it('computes severity percentages and handles zero-issue edge case', () => {
    const empty = computeSeverityPercentages({
      critical: 0,
      high: 0,
      medium: 0,
      low: 0,
      total: 0
    });
    expect(empty.criticalPct).toBe('0.0%');

    const pcts = computeSeverityPercentages({
      critical: 1,
      high: 3,
      medium: 4,
      low: 2,
      total: 10
    });
    expect(pcts).toEqual({
      criticalPct: '10.0%',
      highPct: '30.0%',
      mediumPct: '40.0%',
      lowPct: '20.0%'
    });
  });

  it('builds compact ellipsis pagination items across page ranges', () => {
    expect(buildPaginationItems(1, 1)).toEqual([1]);
    expect(buildPaginationItems(2, 4)).toEqual([1, 2, 3, 4]);
    expect(buildPaginationItems(1, 7)).toEqual([1, 2, '...', 7]);
    expect(buildPaginationItems(4, 7)).toEqual([1, '...', 4, '...', 7]);
    expect(buildPaginationItems(6, 7)).toEqual([1, '...', 6, 7]);
  });

  it('formats energy cost and extracts initials cleanly', () => {
    expect(formatEnergyCost(1240, 161)).toBe('1,240 kWh · $161');
    expect(extractInitials('John Doe')).toBe('JD');
    expect(extractInitials('Cher')).toBe('CH');
    expect(extractInitials('  ')).toBe('JD');
  });
});
