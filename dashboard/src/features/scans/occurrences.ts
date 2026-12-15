export interface Occurrence {
  fingerprint: string;
  ruleId: string;
  location: string;
}
export function compareOccurrences(before: Occurrence[], after: Occurrence[]) {
  const groups = new Map<string, { ruleId: string; before: string[]; after: string[] }>();
  for (const [side, items] of [
    ['before', before],
    ['after', after]
  ] as const) {
    for (const f of items) {
      const key = JSON.stringify([f.ruleId, f.fingerprint]);
      const group = groups.get(key) ?? {
        ruleId: f.ruleId,
        before: [] as string[],
        after: [] as string[]
      };
      group[side].push(f.location);
      groups.set(key, group);
    }
  }
  return Array.from(groups.values(), (g) => ({
    ...g,
    added: Math.max(0, g.after.length - g.before.length),
    resolved: Math.max(0, g.before.length - g.after.length),
    persisting: Math.min(g.before.length, g.after.length)
  }));
}

import type { Scan } from './model';
export function githubSource(scan: Scan, location: string): string | undefined {
  const match = /^(.+):(\d+):(\d+)$/.exec(location);
  if (
    !match?.[1] ||
    !scan.gitCommit ||
    !/^[a-f0-9]{7,64}$/i.test(scan.gitCommit) ||
    !/^[a-z0-9-]+\/[a-z0-9_.-]+$/i.test(scan.repository) ||
    scan.repository.endsWith('/..') ||
    scan.repository.endsWith('/.')
  )
    return;
  const prefix = scan.scanScope?.startsWith('component:') ? scan.scanScope.slice(10) : '';
  if (/^[a-f0-9]{64}$/i.test(prefix) || /^file-[a-f0-9]{16}$/i.test(match[1])) return;
  const parts = (prefix ? prefix + '/' + match[1] : match[1]).replaceAll('\\', '/').split('/');
  if (parts.some((p) => !p || p === '.' || p === '..')) return;
  return (
    'https://github.com/' +
    scan.repository +
    '/blob/' +
    scan.gitCommit +
    '/' +
    parts.map(encodeURIComponent).join('/') +
    '#L' +
    match[2]
  );
}
