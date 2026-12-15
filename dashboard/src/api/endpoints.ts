export const API_ENDPOINTS = {
  overview: '/api/v1/overview',
  teams: '/api/v1/teams',
  teamDetail: (teamId: string | number) => `/api/v1/teams/${encodeURIComponent(String(teamId))}`,
  repositories: '/api/v1/repositories',
  repositoryLookup: (repoName: string) =>
    `/api/v1/repositories/lookup?repo=${encodeURIComponent(repoName)}`,
  leaderboard: '/api/v1/leaderboard',
  authLogin: '/api/v1/auth/login',
  authRegister: '/api/v1/auth/register',
  authRefresh: '/api/v1/auth/refresh',
  authLogout: '/api/v1/auth/logout',
  authMe: '/api/v1/auth/me',
  authSessions: '/api/v1/auth/sessions',
  authSessionRevoke: (sessionId: string) =>
    `/api/v1/auth/sessions/${encodeURIComponent(sessionId)}`,
  authApiKeys: '/api/v1/auth/api-keys',
  health: '/healthz',
  readyz: '/readyz'
} as const;
