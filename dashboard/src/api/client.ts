import { operations, type Operation } from './operations';
export type Params = Record<string, string | number | boolean | undefined | null>;
import { API_ENDPOINTS } from '@/api/endpoints';
import { getEnvConfig } from '@/config/env';
import type { SealedLiveQuery } from '@neon/realtime/client';
import type {
  AuthCredentials,
  HealthResponse,
  LogoutResponse,
  OverviewSummary,
  RegisterPayload,
  RepositoryRecord,
  SessionRecord,
  TeamMutationPayload,
  TeamSummary,
  UserSession
} from '@/types/telemetry';

export interface RealtimeCheck {
  id: string;
  created_at: Date;
}

export class ApiError extends Error {
  readonly status: number;
  readonly code: string;

  constructor(status: number, message: string, code = 'API_ERROR') {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.code = code;
  }
}

export interface ApiClientConfig {
  baseUrl: string;
  timeoutMs?: number;
  fetchImpl?: typeof fetch;
  headers?: Record<string, string>;
  getToken?: () => string | undefined;
  credentials?: RequestCredentials;
  onUnauthorized?: () => Promise<string | undefined>;
}

export interface PaginatedResponse<T> {
  nextCursor?: string | null;
  items: T[];
  total: number;
}

export interface Coverage {
  modeled?: number;
  total: number;
  scanned: number;
  unscanned: number;
  coveragePercentage: number | null;
}

export interface TeamDetailResponse {
  repositoriesNextCursor?: string | null;
  team: TeamSummary;
  repositories: RepositoryRecord[];
}

export class EcoscanApiClient {
  private readonly baseUrl: string;
  private readonly timeoutMs: number | undefined;
  private readonly fetchImpl: typeof fetch;
  private readonly defaultHeaders: Record<string, string>;
  private readonly getToken?: () => string | undefined;
  private readonly credentialsMode?: RequestCredentials;
  private readonly onUnauthorized?: () => Promise<string | undefined>;
  private refreshInFlight: Promise<string | undefined> | null = null;

  constructor(config: ApiClientConfig) {
    this.baseUrl = config.baseUrl.replace(/\/+$/, '');
    this.timeoutMs = config.timeoutMs;
    this.fetchImpl = config.fetchImpl ?? globalThis.fetch.bind(globalThis);
    this.getToken = config.getToken;
    this.credentialsMode = config.credentials;
    this.onUnauthorized = config.onUnauthorized;
    this.defaultHeaders = {
      Accept: 'application/json',
      ...config.headers
    };
  }

  private async request<T>(path: string, init: RequestInit = {}, allowRefresh = true): Promise<T> {
    const url = `${this.baseUrl}${path}`;
    const headers: Record<string, string> = {
      ...this.defaultHeaders,
      ...(init.headers as Record<string, string> | undefined)
    };
    if (init.body && !headers['Content-Type']) {
      headers['Content-Type'] = 'application/json';
    }
    const token = this.getToken?.();
    if (token && !headers.Authorization) {
      headers.Authorization = `Bearer ${token}`;
    }

    const controller =
      this.timeoutMs && typeof AbortController !== 'undefined' ? new AbortController() : undefined;
    const timeoutId =
      controller && this.timeoutMs ? setTimeout(() => controller.abort(), this.timeoutMs) : undefined;

    let res: Response;
    try {
      const fetchInit: RequestInit = {
        ...init,
        headers,
        signal:
          init.signal && controller
            ? AbortSignal.any([init.signal, controller.signal])
            : (init.signal ?? controller?.signal)
      };
      if (this.credentialsMode) {
        fetchInit.credentials = this.credentialsMode;
      }
      res = await this.fetchImpl(url, fetchInit);
    } finally {
      if (timeoutId !== undefined) {
        clearTimeout(timeoutId);
      }
    }

    if (res.status === 401 && !init.signal?.aborted && allowRefresh && this.onUnauthorized) {
      if (!this.refreshInFlight) {
        this.refreshInFlight = this.onUnauthorized().finally(() => {
          this.refreshInFlight = null;
        });
      }
      const nextToken = await this.refreshInFlight;
      if (nextToken) {
        const nextHeaders = { ...headers, Authorization: `Bearer ${nextToken}` };
        return this.request<T>(path, { ...init, headers: nextHeaders }, false);
      }
    }

    if (!res.ok) {
      let message = `HTTP ${res.status}`;
      let code = 'HTTP_ERROR';
      try {
        const body = (await res.json()) as { message?: string; code?: string };
        if (body.message) message = body.message;
        if (body.code) code = body.code;
      } catch {
        // Non-JSON error payload
      }
      throw new ApiError(res.status, message, code);
    }

    if (res.status === 204) return undefined as T;
    return (await res.json()) as T;
  }

  operation<T>(op: Operation, args: Params = {}, body?: unknown, signal?: AbortSignal): Promise<T> {
    const [method, path] = operations[op];
    const fields = { ...args };
    const url = path.replace(/\{(\w+)\}/g, (_, key: string) => {
      const value = fields[key];
      if (!value || ['.', '..'].includes(String(value))) throw new Error('Missing identifier');
      delete fields[key];
      return encodeURIComponent(String(value));
    });
    const params = new URLSearchParams();
    for (const [key, value] of Object.entries(fields)) {
      if (value != null && value !== '') params.set(key, String(value));
    }
    return this.request<T>(url + (params.size ? '?' + params : ''), {
      method,
      signal,
      body: body === undefined ? undefined : JSON.stringify(body)
    });
  }

  getLiveChecks(sessionId: string, signal: AbortSignal): Promise<SealedLiveQuery<RealtimeCheck>> {
    return this.request('/api/v1/realtime/checks', {
      method: 'POST', headers: { 'x-ecoscan-session': sessionId }, signal
    });
  }

  getHealth(): Promise<HealthResponse> {
    return this.request<HealthResponse>(API_ENDPOINTS.health, {}, false);
  }

  getOverview(): Promise<OverviewSummary> {
    return this.request<OverviewSummary>(API_ENDPOINTS.overview);
  }

  getTeams(params?: {
    search?: string;
    cursor?: string;
    limit?: number;
  }): Promise<PaginatedResponse<TeamSummary>> {
    const queryParams = new URLSearchParams();
    if (params?.search) queryParams.set('search', params.search);
    if (params?.cursor) queryParams.set('cursor', params.cursor);
    if (params?.limit) queryParams.set('limit', String(params.limit));
    const query = queryParams.size ? '?' + queryParams.toString() : '';
    return this.request<PaginatedResponse<TeamSummary>>(`${API_ENDPOINTS.teams}${query}`);
  }

  getCoverage(): Promise<Coverage> {
    return this.request<Coverage>(API_ENDPOINTS.repositories + '/coverage');
  }

  async getTeamDetail(teamId: string | number): Promise<TeamDetailResponse> {
    const detail = await this.request<TeamDetailResponse>(API_ENDPOINTS.teamDetail(teamId));
    const seen = new Set<string>();
    while (detail.repositoriesNextCursor) {
      const cursor = detail.repositoriesNextCursor;
      if (seen.has(cursor)) throw new Error('Repeated team directory cursor');
      seen.add(cursor);
      const page = await this.getRepositories({ teamId: detail.team.id, cursor, limit: 500 });
      detail.repositories.push(...page.items);
      detail.repositoriesNextCursor = page.nextCursor ?? null;
    }
    return detail;
  }

  createTeam(payload: TeamMutationPayload): Promise<TeamSummary> {
    return this.request<TeamSummary>(API_ENDPOINTS.teams, {
      method: 'POST',
      body: JSON.stringify(payload)
    });
  }

  updateTeam(teamId: number, payload: TeamMutationPayload): Promise<TeamSummary> {
    return this.request<TeamSummary>(API_ENDPOINTS.teamDetail(teamId), {
      method: 'PUT',
      body: JSON.stringify(payload)
    });
  }

  getRepositories(params?: {
    teamId?: number;
    cursor?: string;
    limit?: number;
    search?: string;
    language?: string;
  }): Promise<PaginatedResponse<RepositoryRecord>> {
    const searchParams = new URLSearchParams();
    if (params?.teamId) searchParams.set('team_id', String(params.teamId));
    if (params?.search) searchParams.set('search', params.search);
    if (params?.cursor) searchParams.set('cursor', params.cursor);
    if (params?.limit) searchParams.set('limit', String(params.limit));
    if (params?.language && params.language !== 'ALL') {
      searchParams.set('language', params.language);
    }
    const qs = searchParams.toString();
    return this.request<PaginatedResponse<RepositoryRecord>>(
      `${API_ENDPOINTS.repositories}${qs ? `?${qs}` : ''}`
    );
  }

  getRepositoryDetail(repoName: string): Promise<RepositoryRecord> {
    return this.request<RepositoryRecord>(API_ENDPOINTS.repositoryLookup(repoName));
  }

  getLeaderboard(): Promise<PaginatedResponse<TeamSummary>> {
    return this.request<PaginatedResponse<TeamSummary>>(API_ENDPOINTS.leaderboard);
  }

  login(credentials: AuthCredentials): Promise<UserSession> {
    return this.request<UserSession>(
      API_ENDPOINTS.authLogin,
      {
        method: 'POST',
        body: JSON.stringify(credentials)
      },
      false
    );
  }

  register(payload: RegisterPayload): Promise<UserSession> {
    return this.request<UserSession>(
      API_ENDPOINTS.authRegister,
      {
        method: 'POST',
        body: JSON.stringify(payload)
      },
      false
    );
  }

  refreshSession(refreshToken?: string): Promise<UserSession> {
    return this.request<UserSession>(
      API_ENDPOINTS.authRefresh,
      {
        method: 'POST',
        body: JSON.stringify(refreshToken ? { refreshToken } : {})
      },
      false
    );
  }

  getCurrentSession(): Promise<UserSession> {
    return this.request<UserSession>(API_ENDPOINTS.authMe);
  }

  listSessions(): Promise<{ items: SessionRecord[] }> {
    return this.request<{ items: SessionRecord[] }>(API_ENDPOINTS.authSessions);
  }

  logout(refreshToken?: string): Promise<LogoutResponse> {
    return this.request<LogoutResponse>(
      API_ENDPOINTS.authLogout,
      {
        method: 'POST',
        body: JSON.stringify(refreshToken ? { refreshToken } : {})
      },
      false
    );
  }
}

export function createEcoscanApiClient(overrides: Partial<ApiClientConfig> = {}): EcoscanApiClient {
  const env = getEnvConfig();
  return new EcoscanApiClient({
    baseUrl: env.apiBaseUrl,
    timeoutMs: env.apiTimeoutMs,
    credentials: 'include',
    ...overrides
  });
}
