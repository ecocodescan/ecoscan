// Rank flexible, equal-work windows from one externally supplied forecast.
import { readFile } from "node:fs/promises";
export function rank(
  { region, source, issuedAt, deadline, energyKwh, durationMinutes, windows },
  now = Date.now(),
) {
  const timestamp = (s) =>
    typeof s === "string" && /(Z|[+-]\d\d:\d\d)$/.test(s) ? Date.parse(s) : NaN;
  if (
    !region?.trim() ||
    !source?.trim() ||
    !(timestamp(issuedAt) <= now && timestamp(deadline) > now) ||
    !Number.isFinite(energyKwh) ||
    energyKwh <= 0 ||
    !Number.isSafeInteger(durationMinutes) ||
    durationMinutes <= 0 ||
    !Array.isArray(windows)
  )
    throw Error("Missing source, region, workload or timestamp with offset");
  const candidates = [];
  for (const { start, end, gridGPerKwh } of windows) {
    const from = timestamp(start),
      to = timestamp(end);
    if (!(to > from) || !Number.isFinite(gridGPerKwh) || gridGPerKwh < 0)
      throw Error("Invalid forecast interval");
    if (
      from >= now &&
      from + durationMinutes * 60000 <= Math.min(to, timestamp(deadline))
    )
      candidates.push({
        start,
        gridGPerKwh,
        operationalG: energyKwh * gridGPerKwh,
      });
  }
  if (!candidates.length) throw Error("No feasible window");
  candidates.sort(
    (a, b) =>
      a.operationalG - b.operationalG ||
      timestamp(a.start) - timestamp(b.start),
  );
  return {
    region,
    source,
    issuedAt,
    basis: "forecast",
    recommended: candidates[0],
    candidates,
  };
}
if (import.meta.main)
  console.log(
    JSON.stringify(
      rank(JSON.parse(await readFile(process.argv[2], "utf8"))),
      null,
      2,
    ),
  );
