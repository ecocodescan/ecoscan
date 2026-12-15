// Run on a trusted scheduler. Export aggregate totals only.
import { spawnSync } from "node:child_process";
import { writeFile } from "node:fs/promises";

export async function pages(get, path, params = {}, cursor = false) {
  const result = [],
    seen = new Set();
  for (;;) {
    const page = await get(path, { ...params, limit: 100 });
    if (!Array.isArray(page.items)) throw Error("Invalid page");
    result.push(...page.items);
    const next = cursor ? page.nextCursor : page.nextAfter;
    if (next == null) return result;
    if (seen.has(next) || seen.size >= 999)
      throw Error("Incomplete report. Check paging or reduce scope.");
    seen.add(next);
    params = { ...params, [cursor ? "cursor" : "after"]: next };
  }
}
export async function summarize(get, now = Date.now()) {
  const [budget, health, jobs, accepted, ignored, scans] = await Promise.all([
    get("targets/progress"),
    pages(get, "repositories/health", { days: 7 }),
    get("scan-jobs"),
    ...["accepted", "false_positive"].map((status) =>
      pages(get, "findings", { status }),
    ),
    get("scans", { limit: 50 }),
  ]);
  const latest = new Map();
  for (const s of scans.items)
    if (s.promoted && !latest.has(s.repository)) latest.set(s.repository, s);
  let regressions = 0;
  for (const s of latest.values()) {
    if (!/^[a-f0-9-]{36}$/i.test(s.scanUuid)) throw Error("Invalid scan ID");
    if ((await get("scans/" + s.scanUuid + "/comparison")).regression)
      regressions++;
  }
  const counts = {
    "Stale repositories (7 days)": health.filter((r) => r.status === "stale")
      .length,
    "Unscanned repositories": health.filter((r) => r.status === "unscanned")
      .length,
    "Failed jobs (last 25 visible)": jobs.jobs.filter(
      (j) => j.state === "failed",
    ).length,
    "Exceptions expiring within 7 days": [...accepted, ...ignored].filter(
      (f) => {
        const expires = Date.parse(f.expiresAt);
        return expires >= now && expires <= now + 7 * 86400000;
      },
    ).length,
    "Regressions (latest promotion per repository in last 50 receipts)":
      regressions,
  };
  for (const key of ["remainingKg", "remainingKwh"])
    if (budget[key] != null && budget[key] < 0)
      counts[
        key === "remainingKg"
          ? "Carbon over budget (kg CO2e)"
          : "Energy over budget (kWh)"
      ] = -budget[key];
  return {
    asOf: new Date(now).toISOString(),
    repositories: health.length,
    budget,
    counts,
    alert: Object.values(counts).some((n) => n > 0),
  };
}
function https(value) {
  const url = new URL(value);
  if (url.protocol !== "https:" || url.username || url.password)
    throw Error("Use an HTTPS URL without credentials");
  return url;
}
async function request(url, init) {
  const response = await fetch(url, {
    ...init,
    redirect: "error",
    signal: AbortSignal.timeout(30000),
  });
  if (!response.ok) throw Error("Request failed with HTTP " + response.status);
  return response;
}
async function main() {
  const env = process.env;
  const base = https(env.ECOSCAN_API_URL);
  let token = env.ECOSCAN_API_TOKEN;
  if (!token && env.REPORT_EMAIL && env.REPORT_PASSWORD) {
    const r = await request(new URL("/api/v1/auth/login", base), {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        email: env.REPORT_EMAIL,
        password: env.REPORT_PASSWORD,
      }),
    });
    token = (await r.json()).accessToken;
  }
  if (!token)
    throw Error("Provide a report account or a short-lived user token");
  const get = async (path, params = {}) => {
    const url = new URL("/api/v1/" + path, base);
    url.search = new URLSearchParams(params);
    return (
      await request(url, { headers: { Authorization: "Bearer " + token } })
    ).json();
  };
  const report = await summarize(get);
  const text = [
    "EcoScan fleet report · " + report.asOf,
    report.repositories + " repositories",
    "Annual modeled kg CO2e / kWh · " +
      (report.budget.annualKg ?? "unknown") +
      " / " +
      (report.budget.annualKwh ?? "unknown"),
    "Without a model · " + report.budget.unmodeled,
    ...Object.entries(report.counts).map(([k, v]) => k + " · " + v),
  ].join("\n");
  console.log(text);
  if (env.REPORT_FILE)
    await writeFile(env.REPORT_FILE, JSON.stringify(report, null, 2) + "\n", {
      mode: 0o600,
      flag: "wx",
    });
  if (!process.argv.includes("--notify") || !report.alert) return;
  for (const [url, payload] of [
    [env.SLACK_WEBHOOK, { text }],
    [env.REPORT_WEBHOOK, report],
  ]) {
    if (url)
      await request(https(url), {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(payload),
      });
  }
  if (env.ALERT_TO) {
    if (!/^[a-z0-9._+]+@[a-z0-9.-]+$/i.test(env.ALERT_TO))
      throw Error("Invalid mailbox");
    const mail = spawnSync("/usr/sbin/sendmail", ["-i", "-t"], {
      input:
        "To: " +
        env.ALERT_TO +
        "\nSubject: EcoScan fleet alerts\nContent-Type: text/plain; charset=utf-8\n\n" +
        text +
        "\n",
      timeout: 30000,
      env: { PATH: "/usr/sbin:/usr/bin:/bin" },
    });
    if (mail.status !== 0) throw Error("Mail delivery failed");
  }
}
if (import.meta.main)
  main().catch(() => {
    console.error(
      "Report failed. Check API, credentials and delivery configuration.",
    );
    process.exitCode = 1;
  });
