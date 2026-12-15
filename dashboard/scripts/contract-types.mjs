import { readFileSync } from 'node:fs';
import { parse } from 'yaml';
const { paths } = parse(readFileSync('openapi/ecoscan-api.draft.yaml', 'utf8'));
const snapshot = readFileSync('src/api/operations.ts', 'utf8');
const operations = JSON.parse(snapshot.slice(snapshot.indexOf('{'), snapshot.lastIndexOf('}') + 1));
const used = new Set();
for (const [path, methods] of Object.entries(paths)) {
  for (const [method, definition] of Object.entries(methods)) {
    const id = definition.operationId;
    if (!id) continue;
    if (used.has(id) || operations[id]?.[0] !== method.toUpperCase() || operations[id]?.[1] !== path)
      throw Error('Regenerate OpenAPI operations for ' + id);
    used.add(id);
  }
}
if (used.size !== Object.keys(operations).length) throw Error('Stale OpenAPI operations');
