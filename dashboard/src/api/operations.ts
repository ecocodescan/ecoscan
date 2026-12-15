export const operations = {
  "listAuditEvents": [
    "GET",
    "/api/v1/audit-events"
  ],
  "manageAccount": [
    "POST",
    "/api/v1/auth/accounts"
  ],
  "listApiKeys": [
    "GET",
    "/api/v1/auth/api-keys"
  ],
  "createApiKey": [
    "POST",
    "/api/v1/auth/api-keys"
  ],
  "revokeKey": [
    "DELETE",
    "/api/v1/auth/api-keys/{keyId}"
  ],
  "rotateKey": [
    "POST",
    "/api/v1/auth/api-keys/{keyId}/rotate"
  ],
  "login": [
    "POST",
    "/api/v1/auth/login"
  ],
  "logout": [
    "POST",
    "/api/v1/auth/logout"
  ],
  "getCurrentUser": [
    "GET",
    "/api/v1/auth/me"
  ],
  "recoverPassword": [
    "POST",
    "/api/v1/auth/recover"
  ],
  "refreshSession": [
    "POST",
    "/api/v1/auth/refresh"
  ],
  "register": [
    "POST",
    "/api/v1/auth/register"
  ],
  "listSessions": [
    "GET",
    "/api/v1/auth/sessions"
  ],
  "revokeSession": [
    "DELETE",
    "/api/v1/auth/sessions/{sessionId}"
  ],
  "compareCarbon": [
    "POST",
    "/api/v1/carbon/compare"
  ],
  "estimateCarbon": [
    "POST",
    "/api/v1/carbon/estimate"
  ],
  "carbonRegions": [
    "GET",
    "/api/v1/carbon/regions"
  ],
  "listFindings": [
    "GET",
    "/api/v1/findings"
  ],
  "findingSummary": [
    "GET",
    "/api/v1/findings/summary"
  ],
  "findingDetail": [
    "GET",
    "/api/v1/findings/{findingId}"
  ],
  "reviewFinding": [
    "PATCH",
    "/api/v1/findings/{findingId}"
  ],
  "findingHistory": [
    "GET",
    "/api/v1/findings/{findingId}/history"
  ],
  "listGcpRegions": [
    "GET",
    "/api/v1/gcp/regions"
  ],
  "receiveGcpPubSubPush": [
    "POST",
    "/api/v1/integrations/gcp/pubsub"
  ],
  "getLeaderboard": [
    "GET",
    "/api/v1/leaderboard"
  ],
  "challenge": [
    "GET",
    "/api/v1/leaderboard/challenge"
  ],
  "listMeasurements": [
    "GET",
    "/api/v1/measurements"
  ],
  "recordMeasurement": [
    "POST",
    "/api/v1/measurements"
  ],
  "getOverview": [
    "GET",
    "/api/v1/overview"
  ],
  "effectivePolicy": [
    "GET",
    "/api/v1/policies"
  ],
  "savePolicy": [
    "PUT",
    "/api/v1/policies"
  ],
  "listRepositories": [
    "GET",
    "/api/v1/repositories"
  ],
  "repositoryBranches": [
    "GET",
    "/api/v1/repositories/branches"
  ],
  "repositoryCoverage": [
    "GET",
    "/api/v1/repositories/coverage"
  ],
  "repositoryHealth": [
    "GET",
    "/api/v1/repositories/health"
  ],
  "getRepositoryDetail": [
    "GET",
    "/api/v1/repositories/lookup"
  ],
  "staleRepositories": [
    "GET",
    "/api/v1/repositories/stale"
  ],
  "unscannedRepositories": [
    "GET",
    "/api/v1/repositories/unscanned"
  ],
  "getRules": [
    "GET",
    "/api/v1/rules"
  ],
  "saveRules": [
    "PUT",
    "/api/v1/rules"
  ],
  "recentJobs": [
    "GET",
    "/api/v1/scan-jobs"
  ],
  "submitJob": [
    "POST",
    "/api/v1/scan-jobs"
  ],
  "jobStatus": [
    "GET",
    "/api/v1/scan-jobs/{jobId}"
  ],
  "listScans": [
    "GET",
    "/api/v1/scans"
  ],
  "ingestScan": [
    "POST",
    "/api/v1/scans"
  ],
  "ingestScanBatch": [
    "POST",
    "/api/v1/scans/batch"
  ],
  "getScanByUuid": [
    "GET",
    "/api/v1/scans/{scanUuid}"
  ],
  "scanComparison": [
    "GET",
    "/api/v1/scans/{scanUuid}/comparison"
  ],
  "scanFindings": [
    "GET",
    "/api/v1/scans/{scanUuid}/findings"
  ],
  "scanSci": [
    "GET",
    "/api/v1/scans/{scanUuid}/sci"
  ],
  "getTarget": [
    "GET",
    "/api/v1/targets"
  ],
  "saveTarget": [
    "PUT",
    "/api/v1/targets"
  ],
  "targetProgress": [
    "GET",
    "/api/v1/targets/progress"
  ],
  "listTeams": [
    "GET",
    "/api/v1/teams"
  ],
  "createTeam": [
    "POST",
    "/api/v1/teams"
  ],
  "getTeamDetail": [
    "GET",
    "/api/v1/teams/{teamId}"
  ],
  "updateTeam": [
    "PUT",
    "/api/v1/teams/{teamId}"
  ],
  "getHealth": [
    "GET",
    "/health"
  ],
  "getHealthz": [
    "GET",
    "/healthz"
  ],
  "getReadyz": [
    "GET",
    "/readyz"
  ]
} as const;
export type Operation = keyof typeof operations;
