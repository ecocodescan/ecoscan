import { test } from "node:test";
import assert from "node:assert/strict";
import { inventory, copyRows } from "./github.mjs";
import { rank } from "./windows.mjs";
import { summarize, pages } from "./report.mjs";
test("discovery keeps original branch, quotes fields, rejects other owners and skips forks", () => {
  const repo = {
    full_name: "good/app",
    language: "C++",
    default_branch: "trunk",
  };
  assert.deepEqual(
    inventory(
      [repo, { ...repo, fork: true }, { ...repo, archived: true }],
      "good",
    ),
    [{ name: "good/app", language: "C++", branch: "trunk" }],
  );
  assert.throws(() => inventory([repo], "other"));
  assert.equal(
    copyRows([{ name: "org/app", language: 'x"y', branch: "a" }]),
    '"org/app","x""y","a"',
  );
});
test("forecast respects deadline, duration, source and units", () => {
  const slot = (h, intensity) => ({
    start: "2030-01-01T0" + h + ":00Z",
    end: "2030-01-01T0" + (h + 1) + ":00Z",
    gridGPerKwh: intensity,
  });
  const plan = {
    region: "test",
    source: "test fixture",
    issuedAt: "2029-12-31T23:00Z",
    deadline: "2030-01-01T03:00Z",
    energyKwh: 3,
    durationMinutes: 30,
    windows: [slot(1, 90), slot(2, 30), slot(3, 0)],
  };
  const time = Date.parse("2030-01-01T00:00Z");
  assert.equal(rank(plan, time).recommended.operationalG, 90);
  for (const invalid of [
    { source: "" },
    { windows: [slot(1, -1)] },
    { durationMinutes: 61 },
  ])
    assert.throws(() => rank({ ...plan, ...invalid }, time));
});
test("aggregate alerts cover budgets, stale scans, expiring exceptions, jobs and regressions", async () => {
  const get = async (path, args) =>
    ({
      "targets/progress": { remainingKg: -3, remainingKwh: 0 },
      "repositories/health": { items: [{ status: "stale" }] },
      "scan-jobs": { jobs: [{ state: "failed" }] },
      findings: {
        items:
          args?.status === "accepted"
            ? [{ expiresAt: "1970-01-02T00:00Z" }]
            : [],
      },
      scans: {
        items: [
          { promoted: true, repository: "private", scanUuid: "a".repeat(36) },
          { promoted: false },
        ],
      },
    })[path] ?? { regression: true };
  const report = await summarize(get, 0);
  assert.equal(report.alert, true);
  assert.deepEqual(Object.values(report.counts), [1, 0, 1, 1, 1, 3]);
  assert.ok(!JSON.stringify(report).includes("private"));
  await assert.rejects(pages(async () => ({ items: [], nextAfter: 1 }), "bad"));
});
