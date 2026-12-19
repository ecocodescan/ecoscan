export type EcoGrade = 'A+' | 'N/A' | 'F' | 'A' | 'B' | 'C' | 'D';
export type QualityGateStatus = 'PENDING' | 'PASSED' | 'FAILED';
export type SeverityLevel = 'CRITICAL' | 'HIGH' | 'MEDIUM' | 'LOW';
export type TimeframeKey = 'wow' | 'qtr' | 'year';
export type TrendMetricKey = 'score' | 'energy' | 'co2' | 'sci';
export type DataMode = 'mock' | 'api';

export interface KpiTrendSlide {
  label: string;
  value: string;
  positive: boolean;
}

export interface SeverityBreakdown {
  critical: number;
  high: number;
  medium: number;
  low: number;
  total: number;
}

export interface RealWorldImpact {
  co2SavedKgYr?: number;
  hasEmissions?: boolean;
  homesPoweredYr: number;
  energySavedKwh: number;
  passengerMilesOffset: number;
  matureTreesNeeded: number;
  vcpuHoursSaved: number;
  cloudRegionNote: string;
}

export interface MetricTimeSeries {
  wow: number[];
  qtr: number[];
  year: number[];
}

export interface MultiMetricTrends {
  dates?: string[];
  score: MetricTimeSeries;
  energy: MetricTimeSeries;
  co2: MetricTimeSeries;
  sci: MetricTimeSeries;
}

export interface TeamMember {
  id: string;
  name: string;
  email: string;
  role: string;
}

export interface RepoReference {
  name: string;
  url: string;
  language: string;
}

export interface TeamSummary {
  rank?: number;
  id: number;
  slug: string;
  name: string;
  lead: string;
  confluenceUrl: string;
  languages: string[];
  members: TeamMember[];
  membersCount: number;
  reposCount: number;
  score: number;
  grade: EcoGrade;
  gate: QualityGateStatus;
  avoidableWasteKwh: number;
  wasteCostUsd: number;
  co2SavedKgYr: number;
  co2EmissionsKgYr: number;
  sciGPer1kReq: number;
  sqaleEdrPct: number;
  severity: SeverityBreakdown;
  trends: MultiMetricTrends;
  realWorldImpact: RealWorldImpact;
}

export interface OffendingFile {
  filePath: string;
  issues: number;
  energyWasteKwh: number;
  co2ImpactKg: number;
  topSeverity: SeverityLevel;
}

export interface OffendingRule {
  ruleId: string;
  ruleName: string;
  count: number;
  energyImpactKwh: number;
  severity: SeverityLevel;
}

export interface SustainabilityFinding {
  id: string;
  severity: SeverityLevel;
  ruleId: string;
  ruleName: string;
  location: string;
  suggestedFix: string;
}

export interface ScanComparison {
  hasPreviousScan?: boolean;
  hasCacheData?: boolean;
  cacheHitPct: number;
  totalIssues: number;
  issuesDelta: number;
  resolvedIssues: number;
  newlyAdded: number;
  filesChanged: number;
  filesReanalyzed: number;
  energyImpactKwh: number;
  co2ImpactKg: number;
  prevScore: number;
  currScore: number;
  sqaleEdrPct: number;
  sqaleGrade: EcoGrade;
}

export interface QualityGatePolicy {
  passed: boolean;
  passedConditions: number;
  totalConditions: number;
  minScore: { actual: number; threshold: number; passed: boolean };
  maxSci: { actual: number; threshold: number; passed: boolean };
  criticalIssues: { actual: number; threshold: number; passed: boolean };
  maxSqaleEdr: { actual: number; threshold: number; passed: boolean };
}

export interface RepositoryRecord {
  id: string;
  name: string;
  teamId: number;
  teamName: string;
  url: string;
  language: string;
  secondaryLanguage: string;
  repoType: 'Single Repo' | 'Monorepo';
  defaultBranch: string;
  cloudRegion: string;
  pue: number;
  score: number;
  grade: EcoGrade;
  gate: QualityGateStatus;
  totalEnergyKwh: number;
  avoidableWasteKwh: number;
  wasteCostUsd: number;
  co2KgYr: number;
  sciGPer1kReq: number;
  sqaleEdrPct: number;
  openIssues: number;
  severity: SeverityBreakdown;
  trends: MultiMetricTrends;
  realWorldImpact: RealWorldImpact;
  qualityGatePolicy: QualityGatePolicy;
  scanComparison: ScanComparison;
  topOffendingFiles: OffendingFile[];
  topOffendingRules: OffendingRule[];
  findings: SustainabilityFinding[];
}

export interface OverviewSummary {
  organizationName: string;
  ecoScore: number;
  grade: EcoGrade;
  avoidableWasteKwh: number;
  wasteCostUsd: number;
  co2EmissionsKgYr: number;
  sciGPer1kReq: number;
  teamsCount: number;
  reposCount: number;
  passedGatesCount: number;
  qualityGatePassRate: number;
  realWorldImpact: RealWorldImpact;
  severity: SeverityBreakdown;
  trends: MultiMetricTrends;
}

export interface UserSession {
  name: string;
  initials: string;
  email: string;
  role: string;
  organization: string;
  authenticated: boolean;
  sessionId?: string;
  accessToken?: string;
  refreshToken?: string;
  tokenType?: string;
  expiresIn?: number;
  refreshExpiresIn?: number;
}

export interface LogoutResponse {
  loggedOut: boolean;
  sessionId?: string;
}

export interface SessionRecord {
  sessionId: string;
  userAgent: string;
  ipAddress: string;
  expiresAt: string;
  lastSeenAt: string;
  createdAt: string;
  current: boolean;
}

export interface HealthResponse {
  status: string;
  service: string;
  version: string;
  openapiVersion: string;
  tlsMode: string;
  pqcKem: string;
  dbSslMode: string;
  gcpRegion: string;
}

export interface TeamMutationPayload {
  name: string;
  lead: string;
  confluenceUrl: string;
  languages: string[];
  members: TeamMember[];
  repos: RepoReference[];
}

export interface AuthCredentials {
  email: string;
  password: string;
}

export interface RegisterPayload {
  invitationCode?: string;
  fullName: string;
  email: string;
  organization: string;
  role: string;
  password: string;
}
