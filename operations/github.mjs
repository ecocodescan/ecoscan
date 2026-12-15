// gh handles its own credentials and pagination. psql receives data via COPY only.
import { execFileSync } from "node:child_process";
export function inventory(rows, org) {
  return rows
    .filter((r) => !r.archived && !r.fork && !r.disabled)
    .map((r) => {
      if (
        !/^[a-z0-9_.-]+\/[a-z0-9_.-]+$/i.test(r.full_name) ||
        r.full_name.split("/")[0].toLowerCase() !== org.toLowerCase() ||
        !r.default_branch ||
        r.default_branch.length > 128
      )
        throw Error("Unexpected GitHub metadata");
      return {
        name: r.full_name,
        language: r.language || "Unknown",
        branch: r.default_branch,
      };
    });
}
export function copyRows(rows) {
  return rows
    .map((r) =>
      [r.name, r.language, r.branch]
        .map((field) => '"' + field.replaceAll('"', '""') + '"')
        .join(","),
    )
    .join("\n");
}
if (import.meta.main) {
  const [org, tenant, team, apply] = process.argv.slice(2);
  if (
    !/^[a-z0-9-]+$/i.test(org || "") ||
    !/^[a-z0-9._-]+$/.test(tenant || "") ||
    !/^\d+$/.test(team || "") ||
    (apply && apply !== "--apply")
  )
    throw Error(
      "Usage: node operations/github.mjs ORG TENANT TEAM_ID [--apply]",
    );
  const raw = execFileSync(
    "gh",
    [
      "api",
      "--hostname",
      "github.com",
      "--paginate",
      "--slurp",
      "orgs/" + org + "/repos?per_page=100",
    ],
    { encoding: "utf8", maxBuffer: 128 * 1024 * 1024 },
  );
  const rows = inventory(JSON.parse(raw).flat(), org);
  if (!apply) console.table(rows);
  else if (rows.length) {
    const sql = await (
      await import("node:fs/promises")
    ).readFile(new URL("./inventory.sql", import.meta.url), "utf8");
    execFileSync(
      "psql",
      [
        "-X",
        "-v",
        "ON_ERROR_STOP=1",
        "-v",
        "tenant=" + tenant,
        "-v",
        "team=" + team,
      ],
      {
        input: sql.replace("-- CSV", () => copyRows(rows)),
        stdio: ["pipe", "inherit", "inherit"],
      },
    );
  }
}
