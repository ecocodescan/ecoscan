import { readFile } from "node:fs/promises";
const { files_scanned: files, issues } = JSON.parse(
  await readFile(process.argv[2], "utf8"),
);
if (!Number.isInteger(files) || !Array.isArray(issues))
  throw Error("Invalid scan report");
const examples = issues.filter((i) =>
  /(^|[\/\\])(tests?|fixtures|playwright|examples?)([\/\\]|$)|\.(spec|test)\./i.test(
    i.file,
  ),
);
console.log("## Ecoscan changed files\n");
console.log(
  files +
    " files analyzed · " +
    issues.length +
    " occurrences · " +
    examples.length +
    " in test or example paths\n",
);
console.log(
  "Counts cover changed files only. Review findings before attributing any savings.\n",
);
const counts = new Map();
for (const issue of issues) {
  const rule = String(issue.rule_id).replace(/[^a-z0-9-]/gi, "");
  counts.set(rule, (counts.get(rule) || 0) + 1);
}
for (const [id, n] of [...counts].sort((a, b) => b[1] - a[1]).slice(0, 20))
  console.log("- " + id + " · " + n);
