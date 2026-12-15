import { readFileSync, writeFileSync } from 'node:fs';
import { parse } from 'yaml';
const { paths } = parse(readFileSync('openapi/ecoscan-api.draft.yaml', 'utf8'));
const operations = {};
for (const [path, methods] of Object.entries(paths)) {
  for (const [method, spec] of Object.entries(methods)) {
    if (spec.operationId) operations[spec.operationId] = [method.toUpperCase(), path];
  }
}
writeFileSync(
  'src/api/operations.ts',
  'export const operations = ' +
    JSON.stringify(operations, null, 2) +
    ' as const;\nexport type Operation = keyof typeof operations;\n'
);
