import { describe, expect, it } from 'vitest';
import { githubSource, compareOccurrences } from '@/features/scans/occurrences';
import { reductions } from '@/features/impact/measurements';

describe('scan and measurement comparisons', () => {
  it('retains duplicate locations and matches moved findings as a group', () => {
    const f = { ruleId: 'GCI74', fingerprint: 'q', location: 'a.py:7' };
    const g = { ...f, location: 'a.py:8' };
    const [group, added] = compareOccurrences(
      [f, g],
      [
        { ...f, location: 'a.py:10' },
        { ...g, ruleId: 'OTHER' }
      ]
    );
    expect(group).toMatchObject({
      before: [f.location, g.location],
      after: ['a.py:10'],
      persisting: 1,
      resolved: 1,
      added: 0
    });
    expect(added?.added).toBe(1);
  });
  it('normalizes workload, propagates absolute meter bounds and rejects incompatible windows', () => {
    const a = {
      sourceId: 'a',
      repository: 'one',
      boundary: 'app',
      intensitySource: 'grid',
      energySource: 'meter',
      energyErrorKwh: 0.5,
      energyKwh: 10,
      gridGPerKwh: 200,
      embodiedG: 0,
      requests: 1000,
      breakdown: {},
      windowStart: '2025-01-01T00:00Z',
      measuredAt: '2025-01-01T01:00Z'
    };
    const b = {
      ...a,
      sourceId: 'b',
      requests: 2000,
      windowStart: a.measuredAt,
      measuredAt: '2025-01-01T02:00Z'
    };
    expect(reductions(a, b)).toEqual({ energy: 5, error: 0.75, carbon: 1000 });
    for (const override of [
      { energySource: undefined },
      { energyErrorKwh: undefined },
      { boundary: 'different' },
      { repository: 'two' },
      { windowStart: a.windowStart }
    ])
      expect(reductions(a, { ...b, ...override })).toBeUndefined();
  });
});

it('builds commit links for module-relative locations and rejects path traversal', () => {
  const scan = {
    repository: 'org/repo',
    scanScope: 'component:api',
    gitCommit: '1234567'
  } as import('@/features/scans/model').Scan;
  expect(githubSource(scan, 'src/a b.rs:5:2')).toBe(
    'https://github.com/org/repo/blob/1234567/api/src/a%20b.rs#L5'
  );
  expect(githubSource(scan, '../key:5:2')).toBeUndefined();
  expect(githubSource({ ...scan, gitCommit: 'main' }, 'a:1:2')).toBeUndefined();
});
