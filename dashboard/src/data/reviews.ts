import type { RepositoryRecord } from '@/types/telemetry';
import { reactive } from 'vue';
export interface Finding {
  id: string | number;
  ruleId: string;
  repository: string;
  severity: string;
  location: string;
  status: string;
  revision: number;
  assignee?: string;
  firstSeen?: string;
  lastSeen?: string;
  expiresAt?: string;
  suggestedFix?: string;
}
export interface Change {
  actor: string;
  event: string;
  comment?: string;
  createdAt: string;
}
export const demoReviews = reactive<Record<string, Finding>>({});
export const demoEvents = reactive<Record<string, Change[]>>({});

// Walk only far enough to fill the requested page or bounded report.
export function* matchingFindings(
  repositories: RepositoryRecord[],
  filters: Record<string, string | number>
): Generator<Finding> {
  const term = String(filters.search || '').toLowerCase();
  for (const repo of repositories) {
    if (filters.repo && repo.name !== filters.repo) continue;
    for (const [index, row] of repo.findings.entries()) {
      if (filters.severity && row.severity !== filters.severity) continue;
      if (term && ![row.ruleId, row.location, repo.name].join(' ').toLowerCase().includes(term))
        continue;
      const id = repo.name + '#' + index;
      const record = demoReviews[id] ?? {
        ...row,
        id,
        repository: repo.name,
        status: 'open',
        revision: 1,
        assignee: ''
      };
      if (filters.assignee && filters.assignee !== record.assignee) continue;
      if (filters.status === 'active') {
        if (!['open', 'in_progress'].includes(record.status)) continue;
      } else if (filters.status && filters.status !== record.status) continue;
      yield record;
    }
  }
}
