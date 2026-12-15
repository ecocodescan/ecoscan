import type {
  MultiMetricTrends,
  OffendingFile,
  OffendingRule,
  OverviewSummary,
  RepositoryRecord,
  SeverityBreakdown,
  SeverityLevel,
  SustainabilityFinding,
  TeamMember,
  TeamSummary
} from '@/types/telemetry';
import {
  calculateRealWorldImpact,
  calculateWasteCostUsd,
  computeEcoGrade,
  deriveGateStatus,
  evaluateQualityGate
} from '@/utils/calculations';

interface SeedRepoSpec {
  name: string;
  language: string;
  secondaryLanguage: string;
  repoType: 'Single Repo' | 'Monorepo';
  cloudRegion: string;
  pue: number;
  score: number;
  totalEnergyKwh: number;
  avoidableWasteKwh: number;
  co2KgYr: number;
  sciGPer1kReq: number;
  sqaleEdrPct: number;
  critical: number;
  high: number;
  medium: number;
  low: number;
}

interface SeedTeamSpec {
  id: number;
  name: string;
  lead: string;
  spaceKey: string;
  languages: string[];
  memberCount: number;
  co2SavedMultiplier: number;
  repos: SeedRepoSpec[];
}

const FIRST_NAMES = [
  'Maya', 'Lucas', 'Nadia', 'Elena', 'Tariq', 'Soren', 'Priya', 'Kenji',
  'Noah', 'Aris', 'Mei', 'Hannah', 'David', 'Omar', 'Chloe', 'Zoe',
  'Ethan', 'Sara', 'Rajesh', 'Nora', 'Samir', 'Mina', 'Leo', 'Anika',
  'Finn', 'Hana', 'Victor', 'Yuki', 'Clara', 'Jonas', 'Darius', 'Rina'
];

const LAST_NAMES = [
  'Lin', 'Weber', 'Okafor', 'Rostova', 'Al-Mansoor', 'Lindqvist', 'Nair', 'Sato',
  'Patel', 'Thorne', 'Chen', 'Kim', 'Park', 'Farooq', 'Martin', 'Brooks',
  'Lind', 'Iyer', 'Jensen', 'Rao', 'Cho', 'Costa', 'Bose', 'Murphy',
  'Novak', 'Tanaka', 'Vance', 'Silva', 'Hassan', 'Rossi', 'Dubois', 'Evans'
];

const TEAM_ROLES = [
  'Staff Engineer',
  'Platform SRE',
  'Senior Backend Engineer',
  'Cloud Architect',
  'Frontend Engineer',
  'Observability Engineer'
];

const CLOUD_REGIONS = [
  { region: 'eu-north-1 (Stockholm)', pue: 1.09 },
  { region: 'ca-central-1 (Montreal)', pue: 1.12 },
  { region: 'us-west-2 (Oregon)', pue: 1.14 },
  { region: 'eu-west-1 (Dublin)', pue: 1.18 },
  { region: 'us-east-1 (Virginia)', pue: 1.24 },
  { region: 'ap-southeast-1 (Singapore)', pue: 1.32 }
];

const RULE_TEMPLATES: Array<{
  ruleId: string;
  ruleName: string;
  severity: SeverityLevel;
  filePattern: (lang: string) => string;
  fix: string;
  kwhEach: number;
}> = [
  {
    ruleId: 'CALLGRAPH-N1',
    ruleName: 'N+1 Query Inside Request Loop',
    severity: 'HIGH',
    filePattern: (l) => (l === 'Go' ? 'internal/store/batch_repo.go' : l === 'Python' ? 'app/services/batch_loader.py' : l === 'Java' ? 'src/main/java/repo/OrderDao.java' : 'src/settlement/batch.rs'),
    fix: 'Hoist DB lookup outside loop using batched IN / ANY($1) query',
    kwhEach: 14.2
  },
  {
    ruleId: 'CAST-06',
    ruleName: 'Unbounded SELECT * Projection',
    severity: 'HIGH',
    filePattern: () => 'sql/ledger_queries.sql',
    fix: 'Specify explicit projection columns and indexed WHERE predicate',
    kwhEach: 11.8
  },
  {
    ruleId: 'AWS-SUS03-ARM',
    ruleName: 'Oversized x86_64 Compute Node Group',
    severity: 'HIGH',
    filePattern: () => 'infra/terraform/eks_nodes.tf',
    fix: 'Migrate workload node group to m7g.large AWS Graviton3 ARM64',
    kwhEach: 16.5
  },
  {
    ruleId: 'GSF-02',
    ruleName: 'Carbon-Blind Batch Scheduling Window',
    severity: 'CRITICAL',
    filePattern: () => 'infra/k8s/batch_cronjob.yaml',
    fix: 'Defer non-urgent batch jobs via KEDA carbon-intensity scaler',
    kwhEach: 24.4
  },
  {
    ruleId: 'RS-02',
    ruleName: 'Redundant Heap Clone Inside Hot Loop',
    severity: 'MEDIUM',
    filePattern: (l) => (l === 'Rust' ? 'src/webhook/retry.rs' : l === 'Go' ? 'pkg/router/dispatch.go' : 'src/workers/retry.ts'),
    fix: 'Borrow immutable slice / reference instead of deep cloning per iteration',
    kwhEach: 6.4
  },
  {
    ruleId: 'AWS-SUS04-LOGS',
    ruleName: 'Infinite CloudWatch Log Retention',
    severity: 'MEDIUM',
    filePattern: () => 'infra/terraform/observability.tf',
    fix: 'Set retention_in_days = 30 and drop verbose debug logs in prod',
    kwhEach: 5.1
  },
  {
    ruleId: 'CAST-09',
    ruleName: 'Unpooled Outbound HTTP Client',
    severity: 'MEDIUM',
    filePattern: (l) => (l === 'Python' ? 'app/clients/http_pool.py' : l === 'Go' ? 'pkg/http/client.go' : 'src/http/client.ts'),
    fix: 'Reuse singleton keep-alive HTTP connection pool across requests',
    kwhEach: 4.9
  },
  {
    ruleId: 'GSF-14',
    ruleName: 'Uncompressed JSON Wire Serialization',
    severity: 'MEDIUM',
    filePattern: (l) => (l === 'TypeScript' ? 'src/api/serializer.ts' : 'src/codec/payload.go'),
    fix: 'Enable zstd/brotli compression and protobuf for internal RPC payloads',
    kwhEach: 4.2
  },
  {
    ruleId: 'RGESN-04',
    ruleName: 'Busy-Wait Polling Without Backoff',
    severity: 'MEDIUM',
    filePattern: (l) => (l === 'Python' ? 'app/workers/poller.py' : 'src/worker/poller.ts'),
    fix: 'Replace tight sleep polling with event-driven queue / channel notify',
    kwhEach: 5.7
  },
  {
    ruleId: 'GSF-21',
    ruleName: 'Synchronous Blocking Disk I/O',
    severity: 'HIGH',
    filePattern: (l) => (l === 'Java' ? 'src/main/java/io/AuditWriter.java' : 'src/audit/writer.ts'),
    fix: 'Switch to buffered asynchronous streaming I/O',
    kwhEach: 8.6
  },
  {
    ruleId: 'GCI89',
    ruleName: 'Unguarded Debug Log String Formatting',
    severity: 'LOW',
    filePattern: (l) => (l === 'Java' ? 'src/main/java/telemetry/Exporter.java' : 'src/telemetry/exporter.ts'),
    fix: 'Wrap debug formatting in level guard or structured lazy logger',
    kwhEach: 1.8
  },
  {
    ruleId: 'GSF-09',
    ruleName: 'Unreferenced Dead Module & Dependencies',
    severity: 'LOW',
    filePattern: () => 'src/legacy/v1_adapter.ts',
    fix: 'Prune unused adapter module and enable tree-shaking in build',
    kwhEach: 1.2
  },
  {
    ruleId: 'AWS-SUS07',
    ruleName: 'Missing S3 Intelligent-Tiering Lifecycle',
    severity: 'LOW',
    filePattern: () => 'infra/terraform/storage_buckets.tf',
    fix: 'Attach 30-day Glacier Instant Retrieval lifecycle policy',
    kwhEach: 2.3
  }
];

function buildTrends(
  currentScore: number,
  currentEnergy: number,
  currentCo2: number,
  currentSci: number
): MultiMetricTrends {
  const mkSeries = (curr: number, delta: number, steps: number, upwardGood: boolean) => {
    const arr: number[] = [];
    for (let i = 0; i < steps; i++) {
      const progress = i / Math.max(1, steps - 1);
      const val = upwardGood
        ? curr - delta * (1 - progress)
        : curr + delta * (1 - progress);
      arr.push(Number(val.toFixed(curr < 10 ? 2 : 1)));
    }
    arr[arr.length - 1] = Number(curr.toFixed(curr < 10 ? 2 : 1));
    return arr;
  };

  return {
    score: {
      wow: mkSeries(currentScore, 4.5, 4, true),
      qtr: mkSeries(currentScore, 8.8, 4, true),
      year: mkSeries(currentScore, 19.6, 12, true)
    },
    energy: {
      wow: mkSeries(currentEnergy, Math.max(6, currentEnergy * 0.14), 4, false),
      qtr: mkSeries(currentEnergy, Math.max(12, currentEnergy * 0.28), 4, false),
      year: mkSeries(currentEnergy, Math.max(24, currentEnergy * 0.54), 12, false)
    },
    co2: {
      wow: mkSeries(currentCo2, Math.max(12, currentCo2 * 0.13), 4, false),
      qtr: mkSeries(currentCo2, Math.max(24, currentCo2 * 0.26), 4, false),
      year: mkSeries(currentCo2, Math.max(48, currentCo2 * 0.52), 12, false)
    },
    sci: {
      wow: mkSeries(currentSci, Math.max(0.12, currentSci * 0.12), 4, false),
      qtr: mkSeries(currentSci, Math.max(0.24, currentSci * 0.25), 4, false),
      year: mkSeries(currentSci, Math.max(0.45, currentSci * 0.58), 12, false)
    }
  };
}

const SEED_TEAMS: SeedTeamSpec[] = [
  {
    id: 1,
    name: 'Green FinOps Squad',
    lead: "Liam O'Connor",
    spaceKey: 'GREENFIN',
    languages: ['Go', 'Rust', 'TypeScript'],
    memberCount: 8,
    co2SavedMultiplier: 16.2,
    repos: [
      {
        name: 'acme/carbon-telemetry-ingest',
        language: 'Go',
        secondaryLanguage: 'SQL',
        repoType: 'Single Repo',
        cloudRegion: 'eu-north-1 (Stockholm)',
        pue: 1.09,
        score: 94.1,
        totalEnergyKwh: 940,
        avoidableWasteKwh: 22,
        co2KgYr: 48.2,
        sciGPer1kReq: 0.52,
        sqaleEdrPct: 1.2,
        critical: 0,
        high: 1,
        medium: 2,
        low: 2
      },
      {
        name: 'acme/graviton-rightsizing-engine',
        language: 'Rust',
        secondaryLanguage: 'Terraform',
        repoType: 'Single Repo',
        cloudRegion: 'eu-north-1 (Stockholm)',
        pue: 1.09,
        score: 92.4,
        totalEnergyKwh: 1120,
        avoidableWasteKwh: 28,
        co2KgYr: 61.5,
        sciGPer1kReq: 0.61,
        sqaleEdrPct: 1.5,
        critical: 0,
        high: 1,
        medium: 3,
        low: 2
      },
      {
        name: 'acme/spot-capacity-orchestrator',
        language: 'TypeScript',
        secondaryLanguage: 'Go',
        repoType: 'Monorepo',
        cloudRegion: 'us-west-2 (Oregon)',
        pue: 1.14,
        score: 90.2,
        totalEnergyKwh: 1280,
        avoidableWasteKwh: 34,
        co2KgYr: 71.0,
        sciGPer1kReq: 0.74,
        sqaleEdrPct: 1.9,
        critical: 0,
        high: 2,
        medium: 4,
        low: 2
      }
    ]
  },
  {
    id: 2,
    name: 'Checkout Velocity',
    lead: 'Mateo Silva',
    spaceKey: 'CHECKOUT',
    languages: ['Rust', 'Java', 'TypeScript'],
    memberCount: 9,
    co2SavedMultiplier: 11.4,
    repos: [
      {
        name: 'acme/payment-gateway',
        language: 'Rust',
        secondaryLanguage: 'SQL',
        repoType: 'Single Repo',
        cloudRegion: 'us-west-2 (Oregon)',
        pue: 1.14,
        score: 89.6,
        totalEnergyKwh: 2140,
        avoidableWasteKwh: 38,
        co2KgYr: 111.3,
        sciGPer1kReq: 0.94,
        sqaleEdrPct: 1.8,
        critical: 0,
        high: 3,
        medium: 5,
        low: 4
      },
      {
        name: 'acme/checkout-orchestrator',
        language: 'Java',
        secondaryLanguage: 'SQL',
        repoType: 'Single Repo',
        cloudRegion: 'us-west-2 (Oregon)',
        pue: 1.14,
        score: 86.4,
        totalEnergyKwh: 2680,
        avoidableWasteKwh: 54,
        co2KgYr: 138.2,
        sciGPer1kReq: 1.18,
        sqaleEdrPct: 2.3,
        critical: 0,
        high: 3,
        medium: 5,
        low: 4
      },
      {
        name: 'acme/idempotency-ledger-svc',
        language: 'Rust',
        secondaryLanguage: 'Protobuf',
        repoType: 'Single Repo',
        cloudRegion: 'ca-central-1 (Montreal)',
        pue: 1.12,
        score: 88.9,
        totalEnergyKwh: 1520,
        avoidableWasteKwh: 32,
        co2KgYr: 79.4,
        sciGPer1kReq: 0.88,
        sqaleEdrPct: 1.7,
        critical: 0,
        high: 2,
        medium: 4,
        low: 3
      }
    ]
  },
  {
    id: 3,
    name: 'StreamForge Pipeline',
    lead: 'Amina Hassan',
    spaceKey: 'STREAM',
    languages: ['Python', 'Rust', 'Scala'],
    memberCount: 7,
    co2SavedMultiplier: 9.8,
    repos: [
      {
        name: 'acme/kafka-event-compactor',
        language: 'Rust',
        secondaryLanguage: 'Protobuf',
        repoType: 'Single Repo',
        cloudRegion: 'eu-north-1 (Stockholm)',
        pue: 1.09,
        score: 88.2,
        totalEnergyKwh: 1840,
        avoidableWasteKwh: 42,
        co2KgYr: 96.4,
        sciGPer1kReq: 0.96,
        sqaleEdrPct: 2.1,
        critical: 0,
        high: 2,
        medium: 5,
        low: 3
      },
      {
        name: 'acme/iceberg-cdc-sink',
        language: 'Scala',
        secondaryLanguage: 'SQL',
        repoType: 'Single Repo',
        cloudRegion: 'us-west-2 (Oregon)',
        pue: 1.14,
        score: 85.4,
        totalEnergyKwh: 2340,
        avoidableWasteKwh: 64,
        co2KgYr: 142.8,
        sciGPer1kReq: 1.24,
        sqaleEdrPct: 2.9,
        critical: 0,
        high: 3,
        medium: 6,
        low: 4
      },
      {
        name: 'acme/parquet-stream-router',
        language: 'Python',
        secondaryLanguage: 'Rust',
        repoType: 'Monorepo',
        cloudRegion: 'ca-central-1 (Montreal)',
        pue: 1.12,
        score: 86.9,
        totalEnergyKwh: 1620,
        avoidableWasteKwh: 48,
        co2KgYr: 108.1,
        sciGPer1kReq: 1.08,
        sqaleEdrPct: 2.4,
        critical: 0,
        high: 2,
        medium: 5,
        low: 4
      }
    ]
  },
  {
    id: 4,
    name: 'Edge Mesh & Ingress',
    lead: 'Soren Lindqvist',
    spaceKey: 'EDGEMESH',
    languages: ['Go', 'Rust'],
    memberCount: 6,
    co2SavedMultiplier: 9.1,
    repos: [
      {
        name: 'acme/envoy-xds-controlplane',
        language: 'Go',
        secondaryLanguage: 'Protobuf',
        repoType: 'Single Repo',
        cloudRegion: 'eu-north-1 (Stockholm)',
        pue: 1.09,
        score: 87.5,
        totalEnergyKwh: 1180,
        avoidableWasteKwh: 38,
        co2KgYr: 82.0,
        sciGPer1kReq: 0.79,
        sqaleEdrPct: 2.0,
        critical: 0,
        high: 2,
        medium: 4,
        low: 3
      },
      {
        name: 'acme/anycast-geo-balancer',
        language: 'Rust',
        secondaryLanguage: 'Terraform',
        repoType: 'Single Repo',
        cloudRegion: 'eu-west-1 (Dublin)',
        pue: 1.18,
        score: 85.8,
        totalEnergyKwh: 1360,
        avoidableWasteKwh: 46,
        co2KgYr: 98.4,
        sciGPer1kReq: 0.91,
        sqaleEdrPct: 2.2,
        critical: 0,
        high: 2,
        medium: 5,
        low: 4
      }
    ]
  },
  {
    id: 5,
    name: 'Zero-Trust Identity',
    lead: 'Claire Dubois',
    spaceKey: 'ZEROTRUST',
    languages: ['Go', 'TypeScript'],
    memberCount: 6,
    co2SavedMultiplier: 8.6,
    repos: [
      {
        name: 'acme/oauth-token-broker',
        language: 'Go',
        secondaryLanguage: 'SQL',
        repoType: 'Single Repo',
        cloudRegion: 'ca-central-1 (Montreal)',
        pue: 1.12,
        score: 86.2,
        totalEnergyKwh: 1410,
        avoidableWasteKwh: 44,
        co2KgYr: 94.6,
        sciGPer1kReq: 0.89,
        sqaleEdrPct: 2.1,
        critical: 0,
        high: 2,
        medium: 4,
        low: 4
      },
      {
        name: 'acme/webauthn-passkey-svc',
        language: 'TypeScript',
        secondaryLanguage: 'Go',
        repoType: 'Single Repo',
        cloudRegion: 'eu-west-1 (Dublin)',
        pue: 1.18,
        score: 84.8,
        totalEnergyKwh: 1120,
        avoidableWasteKwh: 49,
        co2KgYr: 102.5,
        sciGPer1kReq: 1.02,
        sqaleEdrPct: 2.5,
        critical: 0,
        high: 2,
        medium: 5,
        low: 4
      }
    ]
  },
  {
    id: 6,
    name: 'Cloud Pulse Telemetry',
    lead: 'Priya Nair',
    spaceKey: 'PULSE',
    languages: ['Rust', 'Go', 'TypeScript'],
    memberCount: 7,
    co2SavedMultiplier: 7.4,
    repos: [
      {
        name: 'acme/otel-span-tail-sampler',
        language: 'Rust',
        secondaryLanguage: 'Protobuf',
        repoType: 'Single Repo',
        cloudRegion: 'us-west-2 (Oregon)',
        pue: 1.14,
        score: 87.6,
        totalEnergyKwh: 1960,
        avoidableWasteKwh: 52,
        co2KgYr: 118.4,
        sciGPer1kReq: 1.06,
        sqaleEdrPct: 2.3,
        critical: 0,
        high: 2,
        medium: 5,
        low: 3
      },
      {
        name: 'acme/ebpf-wattage-exporter',
        language: 'Rust',
        secondaryLanguage: 'C',
        repoType: 'Single Repo',
        cloudRegion: 'eu-north-1 (Stockholm)',
        pue: 1.09,
        score: 85.1,
        totalEnergyKwh: 1480,
        avoidableWasteKwh: 58,
        co2KgYr: 126.0,
        sciGPer1kReq: 1.12,
        sqaleEdrPct: 2.7,
        critical: 0,
        high: 3,
        medium: 6,
        low: 4
      },
      {
        name: 'acme/prometheus-remote-compactor',
        language: 'Go',
        secondaryLanguage: 'YAML',
        repoType: 'Single Repo',
        cloudRegion: 'us-west-2 (Oregon)',
        pue: 1.14,
        score: 82.8,
        totalEnergyKwh: 2210,
        avoidableWasteKwh: 68,
        co2KgYr: 149.2,
        sciGPer1kReq: 1.29,
        sqaleEdrPct: 3.1,
        critical: 0,
        high: 3,
        medium: 7,
        low: 5
      }
    ]
  },
  {
    id: 7,
    name: 'Storefront Experience',
    lead: 'Sofia Rossi',
    spaceKey: 'STOREFRONT',
    languages: ['TypeScript', 'Vue'],
    memberCount: 7,
    co2SavedMultiplier: 7.8,
    repos: [
      {
        name: 'acme/storefront-ssr-web',
        language: 'TypeScript',
        secondaryLanguage: 'Vue',
        repoType: 'Monorepo',
        cloudRegion: 'eu-west-1 (Dublin)',
        pue: 1.18,
        score: 85.9,
        totalEnergyKwh: 1120,
        avoidableWasteKwh: 46,
        co2KgYr: 94.2,
        sciGPer1kReq: 0.68,
        sqaleEdrPct: 1.9,
        critical: 0,
        high: 2,
        medium: 4,
        low: 3
      },
      {
        name: 'acme/design-tokens-cdn',
        language: 'TypeScript',
        secondaryLanguage: 'CSS',
        repoType: 'Single Repo',
        cloudRegion: 'eu-north-1 (Stockholm)',
        pue: 1.09,
        score: 84.2,
        totalEnergyKwh: 890,
        avoidableWasteKwh: 49,
        co2KgYr: 88.6,
        sciGPer1kReq: 0.72,
        sqaleEdrPct: 2.2,
        critical: 0,
        high: 1,
        medium: 5,
        low: 4
      }
    ]
  },
  {
    id: 8,
    name: 'Ledger & Billing Core',
    lead: 'Kenji Sato',
    spaceKey: 'BILLING',
    languages: ['TypeScript', 'Go', 'Java'],
    memberCount: 6,
    co2SavedMultiplier: 6.4,
    repos: [
      {
        name: 'acme/usage-metering-engine',
        language: 'Go',
        secondaryLanguage: 'SQL',
        repoType: 'Single Repo',
        cloudRegion: 'us-west-2 (Oregon)',
        pue: 1.14,
        score: 83.4,
        totalEnergyKwh: 1740,
        avoidableWasteKwh: 64,
        co2KgYr: 138.0,
        sciGPer1kReq: 1.19,
        sqaleEdrPct: 2.8,
        critical: 0,
        high: 3,
        medium: 6,
        low: 4
      },
      {
        name: 'acme/stripe-reconciliation-svc',
        language: 'TypeScript',
        secondaryLanguage: 'SQL',
        repoType: 'Single Repo',
        cloudRegion: 'us-east-1 (Virginia)',
        pue: 1.24,
        score: 81.2,
        totalEnergyKwh: 1920,
        avoidableWasteKwh: 74,
        co2KgYr: 162.4,
        sciGPer1kReq: 1.34,
        sqaleEdrPct: 3.3,
        critical: 0,
        high: 3,
        medium: 7,
        low: 5
      }
    ]
  },
  {
    id: 9,
    name: 'Mobile Horizon',
    lead: 'Tariq Al-Mansoor',
    spaceKey: 'MOBILE',
    languages: ['Kotlin', 'TypeScript', 'Go'],
    memberCount: 6,
    co2SavedMultiplier: 6.2,
    repos: [
      {
        name: 'acme/android-offline-sync',
        language: 'Kotlin',
        secondaryLanguage: 'SQL',
        repoType: 'Single Repo',
        cloudRegion: 'eu-west-1 (Dublin)',
        pue: 1.18,
        score: 83.1,
        totalEnergyKwh: 1460,
        avoidableWasteKwh: 62,
        co2KgYr: 132.5,
        sciGPer1kReq: 1.14,
        sqaleEdrPct: 2.9,
        critical: 0,
        high: 3,
        medium: 6,
        low: 4
      },
      {
        name: 'acme/push-notification-fanout',
        language: 'Go',
        secondaryLanguage: 'Protobuf',
        repoType: 'Single Repo',
        cloudRegion: 'us-west-2 (Oregon)',
        pue: 1.14,
        score: 81.9,
        totalEnergyKwh: 1690,
        avoidableWasteKwh: 69,
        co2KgYr: 148.0,
        sciGPer1kReq: 1.28,
        sqaleEdrPct: 3.2,
        critical: 0,
        high: 3,
        medium: 6,
        low: 5
      }
    ]
  },
  {
    id: 10,
    name: 'Discovery & Vector Search',
    lead: 'Noah Patel',
    spaceKey: 'SEARCH',
    languages: ['Rust', 'Java', 'Python'],
    memberCount: 7,
    co2SavedMultiplier: 5.5,
    repos: [
      {
        name: 'acme/opensearch-knn-indexer',
        language: 'Java',
        secondaryLanguage: 'Python',
        repoType: 'Single Repo',
        cloudRegion: 'us-east-1 (Virginia)',
        pue: 1.24,
        score: 80.5,
        totalEnergyKwh: 2890,
        avoidableWasteKwh: 88,
        co2KgYr: 214.0,
        sciGPer1kReq: 1.42,
        sqaleEdrPct: 3.6,
        critical: 0,
        high: 4,
        medium: 8,
        low: 5
      },
      {
        name: 'acme/autocomplete-edge-cache',
        language: 'Rust',
        secondaryLanguage: 'TypeScript',
        repoType: 'Single Repo',
        cloudRegion: 'eu-west-1 (Dublin)',
        pue: 1.18,
        score: 82.4,
        totalEnergyKwh: 1420,
        avoidableWasteKwh: 66,
        co2KgYr: 142.8,
        sciGPer1kReq: 1.18,
        sqaleEdrPct: 2.8,
        critical: 0,
        high: 3,
        medium: 6,
        low: 4
      }
    ]
  },
  {
    id: 11,
    name: 'Developer Velocity',
    lead: 'Hannah Kim',
    spaceKey: 'DEVVEL',
    languages: ['Go', 'TypeScript', 'Rust'],
    memberCount: 5,
    co2SavedMultiplier: 6.0,
    repos: [
      {
        name: 'acme/bazel-remote-cache-gw',
        language: 'Go',
        secondaryLanguage: 'Terraform',
        repoType: 'Single Repo',
        cloudRegion: 'us-west-2 (Oregon)',
        pue: 1.14,
        score: 85.4,
        totalEnergyKwh: 1580,
        avoidableWasteKwh: 48,
        co2KgYr: 96.5,
        sciGPer1kReq: 0.92,
        sqaleEdrPct: 2.1,
        critical: 0,
        high: 2,
        medium: 4,
        low: 3
      },
      {
        name: 'acme/green-ci-scheduler',
        language: 'TypeScript',
        secondaryLanguage: 'YAML',
        repoType: 'Monorepo',
        cloudRegion: 'eu-north-1 (Stockholm)',
        pue: 1.09,
        score: 81.6,
        totalEnergyKwh: 1840,
        avoidableWasteKwh: 72,
        co2KgYr: 146.2,
        sciGPer1kReq: 1.31,
        sqaleEdrPct: 3.1,
        critical: 0,
        high: 3,
        medium: 6,
        low: 5
      }
    ]
  },
  {
    id: 12,
    name: 'Kube Carbon Runtime',
    lead: 'Elena Vance',
    spaceKey: 'KUBERUN',
    languages: ['Go', 'Python', 'Terraform'],
    memberCount: 6,
    co2SavedMultiplier: 5.9,
    repos: [
      {
        name: 'acme/karpenter-carbon-provisioner',
        language: 'Go',
        secondaryLanguage: 'Terraform',
        repoType: 'Single Repo',
        cloudRegion: 'us-west-2 (Oregon)',
        pue: 1.14,
        score: 86.2,
        totalEnergyKwh: 1490,
        avoidableWasteKwh: 45,
        co2KgYr: 91.2,
        sciGPer1kReq: 0.86,
        sqaleEdrPct: 2.0,
        critical: 0,
        high: 2,
        medium: 5,
        low: 4
      },
      {
        name: 'acme/keda-carbon-scaler',
        language: 'Go',
        secondaryLanguage: 'Python',
        repoType: 'Single Repo',
        cloudRegion: 'ca-central-1 (Montreal)',
        pue: 1.12,
        score: 83.5,
        totalEnergyKwh: 1620,
        avoidableWasteKwh: 58,
        co2KgYr: 118.2,
        sciGPer1kReq: 1.09,
        sqaleEdrPct: 2.6,
        critical: 0,
        high: 3,
        medium: 5,
        low: 5
      }
    ]
  },
  {
    id: 13,
    name: 'API Federation Guild',
    lead: 'Omar Farooq',
    spaceKey: 'APIFED',
    languages: ['Go', 'TypeScript'],
    memberCount: 5,
    co2SavedMultiplier: 5.1,
    repos: [
      {
        name: 'acme/idle-pod-reaper',
        language: 'Go',
        secondaryLanguage: 'YAML',
        repoType: 'Single Repo',
        cloudRegion: 'eu-west-1 (Dublin)',
        pue: 1.18,
        score: 82.9,
        totalEnergyKwh: 1390,
        avoidableWasteKwh: 62,
        co2KgYr: 125.0,
        sciGPer1kReq: 1.16,
        sqaleEdrPct: 2.7,
        critical: 0,
        high: 3,
        medium: 6,
        low: 6
      },
      {
        name: 'acme/graphql-federation-gw',
        language: 'TypeScript',
        secondaryLanguage: 'Go',
        repoType: 'Single Repo',
        cloudRegion: 'us-east-1 (Virginia)',
        pue: 1.24,
        score: 80.2,
        totalEnergyKwh: 2140,
        avoidableWasteKwh: 84,
        co2KgYr: 186.4,
        sciGPer1kReq: 1.44,
        sqaleEdrPct: 3.4,
        critical: 0,
        high: 4,
        medium: 7,
        low: 5
      }
    ]
  },
  {
    id: 14,
    name: 'Experimentation & Flags',
    lead: 'Zoe Chen',
    spaceKey: 'FLAGS',
    languages: ['Rust', 'TypeScript'],
    memberCount: 4,
    co2SavedMultiplier: 4.9,
    repos: [
      {
        name: 'acme/openfeature-flag-eval',
        language: 'Rust',
        secondaryLanguage: 'TypeScript',
        repoType: 'Single Repo',
        cloudRegion: 'eu-north-1 (Stockholm)',
        pue: 1.09,
        score: 84.1,
        totalEnergyKwh: 1050,
        avoidableWasteKwh: 52,
        co2KgYr: 104.2,
        sciGPer1kReq: 0.98,
        sqaleEdrPct: 2.4,
        critical: 0,
        high: 2,
        medium: 5,
        low: 4
      },
      {
        name: 'acme/ab-bandit-allocator',
        language: 'TypeScript',
        secondaryLanguage: 'Python',
        repoType: 'Single Repo',
        cloudRegion: 'us-west-2 (Oregon)',
        pue: 1.14,
        score: 80.8,
        totalEnergyKwh: 1380,
        avoidableWasteKwh: 74,
        co2KgYr: 152.0,
        sciGPer1kReq: 1.36,
        sqaleEdrPct: 3.2,
        critical: 0,
        high: 3,
        medium: 6,
        low: 5
      }
    ]
  },
  {
    id: 15,
    name: 'Event Horizon Mesh',
    lead: 'Chloe Martin',
    spaceKey: 'EVENTS',
    languages: ['Go', 'TypeScript'],
    memberCount: 5,
    co2SavedMultiplier: 4.4,
    repos: [
      {
        name: 'acme/cloudevents-schema-reg',
        language: 'Go',
        secondaryLanguage: 'Protobuf',
        repoType: 'Single Repo',
        cloudRegion: 'us-west-2 (Oregon)',
        pue: 1.14,
        score: 81.4,
        totalEnergyKwh: 1620,
        avoidableWasteKwh: 78,
        co2KgYr: 164.5,
        sciGPer1kReq: 1.32,
        sqaleEdrPct: 3.1,
        critical: 0,
        high: 3,
        medium: 7,
        low: 5
      },
      {
        name: 'acme/deadletter-replay-svc',
        language: 'TypeScript',
        secondaryLanguage: 'SQL',
        repoType: 'Single Repo',
        cloudRegion: 'us-east-1 (Virginia)',
        pue: 1.24,
        score: 77.6,
        totalEnergyKwh: 2040,
        avoidableWasteKwh: 108,
        co2KgYr: 238.0,
        sciGPer1kReq: 1.62,
        sqaleEdrPct: 4.4,
        critical: 1,
        high: 5,
        medium: 9,
        low: 6
      }
    ]
  },
  {
    id: 16,
    name: 'Omnichannel Notify',
    lead: 'Lucas Meyer',
    spaceKey: 'NOTIFY',
    languages: ['Go', 'TypeScript'],
    memberCount: 4,
    co2SavedMultiplier: 4.6,
    repos: [
      {
        name: 'acme/email-ses-dispatcher',
        language: 'Go',
        secondaryLanguage: 'Terraform',
        repoType: 'Single Repo',
        cloudRegion: 'eu-west-1 (Dublin)',
        pue: 1.18,
        score: 81.2,
        totalEnergyKwh: 1410,
        avoidableWasteKwh: 71,
        co2KgYr: 149.8,
        sciGPer1kReq: 1.29,
        sqaleEdrPct: 3.0,
        critical: 0,
        high: 3,
        medium: 6,
        low: 5
      },
      {
        name: 'acme/webhook-delivery-pool',
        language: 'TypeScript',
        secondaryLanguage: 'Go',
        repoType: 'Single Repo',
        cloudRegion: 'us-west-2 (Oregon)',
        pue: 1.14,
        score: 80.1,
        totalEnergyKwh: 1580,
        avoidableWasteKwh: 82,
        co2KgYr: 168.4,
        sciGPer1kReq: 1.41,
        sqaleEdrPct: 3.5,
        critical: 0,
        high: 3,
        medium: 7,
        low: 6
      }
    ]
  },
  {
    id: 17,
    name: 'Applied ML Inference',
    lead: 'Dr. Aris Thorne',
    spaceKey: 'MLINF',
    languages: ['Python', 'Rust', 'C++'],
    memberCount: 6,
    co2SavedMultiplier: 3.2,
    repos: [
      {
        name: 'acme/triton-quantized-runner',
        language: 'Python',
        secondaryLanguage: 'C++',
        repoType: 'Monorepo',
        cloudRegion: 'us-east-1 (Virginia)',
        pue: 1.24,
        score: 74.2,
        totalEnergyKwh: 6410,
        avoidableWasteKwh: 242,
        co2KgYr: 540.0,
        sciGPer1kReq: 2.64,
        sqaleEdrPct: 6.4,
        critical: 2,
        high: 7,
        medium: 12,
        low: 7
      },
      {
        name: 'acme/gpu-idle-reaper',
        language: 'Python',
        secondaryLanguage: 'Go',
        repoType: 'Single Repo',
        cloudRegion: 'us-west-2 (Oregon)',
        pue: 1.14,
        score: 78.6,
        totalEnergyKwh: 3920,
        avoidableWasteKwh: 164,
        co2KgYr: 368.0,
        sciGPer1kReq: 1.88,
        sqaleEdrPct: 4.8,
        critical: 1,
        high: 5,
        medium: 10,
        low: 6
      },
      {
        name: 'acme/feature-store-online',
        language: 'Rust',
        secondaryLanguage: 'Python',
        repoType: 'Single Repo',
        cloudRegion: 'us-west-2 (Oregon)',
        pue: 1.14,
        score: 80.4,
        totalEnergyKwh: 2680,
        avoidableWasteKwh: 96,
        co2KgYr: 212.0,
        sciGPer1kReq: 1.48,
        sqaleEdrPct: 3.9,
        critical: 0,
        high: 4,
        medium: 8,
        low: 5
      }
    ]
  },
  {
    id: 18,
    name: 'Media Flow Studio',
    lead: 'Mei Lin',
    spaceKey: 'MEDIA',
    languages: ['Rust', 'Python', 'TypeScript'],
    memberCount: 5,
    co2SavedMultiplier: 3.5,
    repos: [
      {
        name: 'acme/av1-transcode-pipeline',
        language: 'Rust',
        secondaryLanguage: 'C++',
        repoType: 'Monorepo',
        cloudRegion: 'us-east-1 (Virginia)',
        pue: 1.24,
        score: 76.1,
        totalEnergyKwh: 4820,
        avoidableWasteKwh: 198,
        co2KgYr: 446.0,
        sciGPer1kReq: 2.18,
        sqaleEdrPct: 5.4,
        critical: 1,
        high: 6,
        medium: 10,
        low: 6
      },
      {
        name: 'acme/adaptive-hls-packager',
        language: 'Go',
        secondaryLanguage: 'TypeScript',
        repoType: 'Single Repo',
        cloudRegion: 'eu-west-1 (Dublin)',
        pue: 1.18,
        score: 80.9,
        totalEnergyKwh: 2240,
        avoidableWasteKwh: 92,
        co2KgYr: 198.4,
        sciGPer1kReq: 1.45,
        sqaleEdrPct: 3.8,
        critical: 0,
        high: 4,
        medium: 8,
        low: 5
      }
    ]
  },
  {
    id: 19,
    name: 'Partner Ecosystem API',
    lead: 'Sara Lind',
    spaceKey: 'PARTNERS',
    languages: ['TypeScript', 'Java'],
    memberCount: 5,
    co2SavedMultiplier: 4.5,
    repos: [
      {
        name: 'acme/partner-oauth-portal',
        language: 'TypeScript',
        secondaryLanguage: 'Vue',
        repoType: 'Single Repo',
        cloudRegion: 'eu-west-1 (Dublin)',
        pue: 1.18,
        score: 82.6,
        totalEnergyKwh: 1340,
        avoidableWasteKwh: 64,
        co2KgYr: 136.2,
        sciGPer1kReq: 1.22,
        sqaleEdrPct: 2.9,
        critical: 0,
        high: 3,
        medium: 6,
        low: 5
      },
      {
        name: 'acme/webhook-signing-proxy',
        language: 'Java',
        secondaryLanguage: 'SQL',
        repoType: 'Single Repo',
        cloudRegion: 'us-east-1 (Virginia)',
        pue: 1.24,
        score: 80.3,
        totalEnergyKwh: 1760,
        avoidableWasteKwh: 82,
        co2KgYr: 178.4,
        sciGPer1kReq: 1.46,
        sqaleEdrPct: 3.7,
        critical: 0,
        high: 4,
        medium: 7,
        low: 5
      }
    ]
  },
  {
    id: 20,
    name: 'Immutable Audit Vault',
    lead: 'Ethan Brooks',
    spaceKey: 'AUDIT',
    languages: ['Rust', 'Go'],
    memberCount: 5,
    co2SavedMultiplier: 4.1,
    repos: [
      {
        name: 'acme/merkle-audit-log-svc',
        language: 'Rust',
        secondaryLanguage: 'SQL',
        repoType: 'Single Repo',
        cloudRegion: 'ca-central-1 (Montreal)',
        pue: 1.12,
        score: 81.8,
        totalEnergyKwh: 1840,
        avoidableWasteKwh: 76,
        co2KgYr: 168.0,
        sciGPer1kReq: 1.38,
        sqaleEdrPct: 3.4,
        critical: 0,
        high: 3,
        medium: 7,
        low: 5
      },
      {
        name: 'acme/soc2-evidence-collector',
        language: 'Go',
        secondaryLanguage: 'Python',
        repoType: 'Single Repo',
        cloudRegion: 'us-east-1 (Virginia)',
        pue: 1.24,
        score: 76.4,
        totalEnergyKwh: 2310,
        avoidableWasteKwh: 118,
        co2KgYr: 262.0,
        sciGPer1kReq: 1.72,
        sqaleEdrPct: 4.9,
        critical: 1,
        high: 5,
        medium: 9,
        low: 6
      }
    ]
  },
  {
    id: 21,
    name: 'Risk & Fraud Shield',
    lead: 'Rajesh Iyer',
    spaceKey: 'FRAUD',
    languages: ['Java', 'Python', 'Scala'],
    memberCount: 6,
    co2SavedMultiplier: 3.6,
    repos: [
      {
        name: 'acme/realtime-scoring-flink',
        language: 'Scala',
        secondaryLanguage: 'Java',
        repoType: 'Monorepo',
        cloudRegion: 'us-east-1 (Virginia)',
        pue: 1.24,
        score: 75.8,
        totalEnergyKwh: 3640,
        avoidableWasteKwh: 162,
        co2KgYr: 364.0,
        sciGPer1kReq: 1.94,
        sqaleEdrPct: 5.2,
        critical: 1,
        high: 6,
        medium: 10,
        low: 6
      },
      {
        name: 'acme/device-fingerprint-api',
        language: 'Go',
        secondaryLanguage: 'TypeScript',
        repoType: 'Single Repo',
        cloudRegion: 'eu-west-1 (Dublin)',
        pue: 1.18,
        score: 80.7,
        totalEnergyKwh: 1920,
        avoidableWasteKwh: 88,
        co2KgYr: 192.0,
        sciGPer1kReq: 1.47,
        sqaleEdrPct: 3.8,
        critical: 0,
        high: 4,
        medium: 8,
        low: 5
      }
    ]
  },
  {
    id: 22,
    name: 'Inventory & Fulfillment',
    lead: 'Nora Jensen',
    spaceKey: 'INVENTORY',
    languages: ['Java', 'TypeScript'],
    memberCount: 5,
    co2SavedMultiplier: 4.3,
    repos: [
      {
        name: 'acme/stock-reservation-saga',
        language: 'Java',
        secondaryLanguage: 'SQL',
        repoType: 'Single Repo',
        cloudRegion: 'us-west-2 (Oregon)',
        pue: 1.14,
        score: 81.1,
        totalEnergyKwh: 1860,
        avoidableWasteKwh: 86,
        co2KgYr: 184.0,
        sciGPer1kReq: 1.39,
        sqaleEdrPct: 3.6,
        critical: 0,
        high: 4,
        medium: 7,
        low: 5
      },
      {
        name: 'acme/warehouse-slot-optimizer',
        language: 'Python',
        secondaryLanguage: 'SQL',
        repoType: 'Single Repo',
        cloudRegion: 'us-east-1 (Virginia)',
        pue: 1.24,
        score: 80.2,
        totalEnergyKwh: 2040,
        avoidableWasteKwh: 94,
        co2KgYr: 206.0,
        sciGPer1kReq: 1.48,
        sqaleEdrPct: 3.9,
        critical: 0,
        high: 4,
        medium: 8,
        low: 6
      }
    ]
  },
  {
    id: 23,
    name: 'Storage Lifecycle Ops',
    lead: 'Hana Novak',
    spaceKey: 'STORAGE',
    languages: ['Python', 'Go', 'Terraform'],
    memberCount: 5,
    co2SavedMultiplier: 4.8,
    repos: [
      {
        name: 'acme/s3-intelligent-tierer',
        language: 'Python',
        secondaryLanguage: 'Terraform',
        repoType: 'Single Repo',
        cloudRegion: 'ca-central-1 (Montreal)',
        pue: 1.12,
        score: 83.2,
        totalEnergyKwh: 1640,
        avoidableWasteKwh: 72,
        co2KgYr: 158.2,
        sciGPer1kReq: 1.21,
        sqaleEdrPct: 2.9,
        critical: 0,
        high: 3,
        medium: 6,
        low: 5
      },
      {
        name: 'acme/parquet-vacuum-daemon',
        language: 'Go',
        secondaryLanguage: 'SQL',
        repoType: 'Single Repo',
        cloudRegion: 'us-west-2 (Oregon)',
        pue: 1.14,
        score: 81.5,
        totalEnergyKwh: 1790,
        avoidableWasteKwh: 84,
        co2KgYr: 179.0,
        sciGPer1kReq: 1.35,
        sqaleEdrPct: 3.3,
        critical: 0,
        high: 3,
        medium: 7,
        low: 5
      }
    ]
  },
  {
    id: 24,
    name: 'Cache & State Grid',
    lead: 'Finn Murphy',
    spaceKey: 'CACHE',
    languages: ['Rust', 'Go', 'TypeScript'],
    memberCount: 5,
    co2SavedMultiplier: 4.0,
    repos: [
      {
        name: 'acme/valkey-cluster-operator',
        language: 'Go',
        secondaryLanguage: 'Rust',
        repoType: 'Single Repo',
        cloudRegion: 'eu-west-1 (Dublin)',
        pue: 1.18,
        score: 82.0,
        totalEnergyKwh: 1910,
        avoidableWasteKwh: 88,
        co2KgYr: 188.0,
        sciGPer1kReq: 1.37,
        sqaleEdrPct: 3.4,
        critical: 0,
        high: 4,
        medium: 7,
        low: 5
      },
      {
        name: 'acme/bloom-filter-sidecar',
        language: 'Rust',
        secondaryLanguage: 'C',
        repoType: 'Single Repo',
        cloudRegion: 'us-east-1 (Virginia)',
        pue: 1.24,
        score: 76.9,
        totalEnergyKwh: 2140,
        avoidableWasteKwh: 122,
        co2KgYr: 268.0,
        sciGPer1kReq: 1.66,
        sqaleEdrPct: 4.7,
        critical: 1,
        high: 5,
        medium: 9,
        low: 6
      }
    ]
  },
  {
    id: 25,
    name: 'Privacy & Compliance Ops',
    lead: 'Victor Hugo',
    spaceKey: 'PRIVACY',
    languages: ['Go', 'Python'],
    memberCount: 4,
    co2SavedMultiplier: 4.2,
    repos: [
      {
        name: 'acme/gdpr-erasure-orchestrator',
        language: 'Go',
        secondaryLanguage: 'SQL',
        repoType: 'Single Repo',
        cloudRegion: 'eu-north-1 (Stockholm)',
        pue: 1.09,
        score: 82.4,
        totalEnergyKwh: 1480,
        avoidableWasteKwh: 68,
        co2KgYr: 144.0,
        sciGPer1kReq: 1.24,
        sqaleEdrPct: 3.0,
        critical: 0,
        high: 3,
        medium: 6,
        low: 5
      },
      {
        name: 'acme/pii-redaction-proxy',
        language: 'Rust',
        secondaryLanguage: 'Python',
        repoType: 'Single Repo',
        cloudRegion: 'eu-west-1 (Dublin)',
        pue: 1.18,
        score: 80.6,
        totalEnergyKwh: 1620,
        avoidableWasteKwh: 79,
        co2KgYr: 168.5,
        sciGPer1kReq: 1.42,
        sqaleEdrPct: 3.5,
        critical: 0,
        high: 3,
        medium: 7,
        low: 5
      }
    ]
  },
  {
    id: 26,
    name: 'Docs & API Portal',
    lead: 'Leo Costa',
    spaceKey: 'DOCS',
    languages: ['TypeScript', 'Vue'],
    memberCount: 4,
    co2SavedMultiplier: 3.9,
    repos: [
      {
        name: 'acme/openapi-sandbox-docs',
        language: 'TypeScript',
        secondaryLanguage: 'Vue',
        repoType: 'Single Repo',
        cloudRegion: 'eu-west-1 (Dublin)',
        pue: 1.18,
        score: 81.9,
        totalEnergyKwh: 960,
        avoidableWasteKwh: 54,
        co2KgYr: 112.0,
        sciGPer1kReq: 1.08,
        sqaleEdrPct: 2.7,
        critical: 0,
        high: 2,
        medium: 5,
        low: 4
      },
      {
        name: 'acme/changelog-feed-generator',
        language: 'TypeScript',
        secondaryLanguage: 'Markdown',
        repoType: 'Single Repo',
        cloudRegion: 'us-east-1 (Virginia)',
        pue: 1.24,
        score: 74.8,
        totalEnergyKwh: 1420,
        avoidableWasteKwh: 98,
        co2KgYr: 214.0,
        sciGPer1kReq: 1.69,
        sqaleEdrPct: 5.1,
        critical: 1,
        high: 4,
        medium: 8,
        low: 6
      }
    ]
  },
  {
    id: 27,
    name: 'Revenue Insights Lab',
    lead: 'Anika Bose',
    spaceKey: 'REVLAB',
    languages: ['Python', 'SQL', 'TypeScript'],
    memberCount: 5,
    co2SavedMultiplier: 3.4,
    repos: [
      {
        name: 'acme/dbt-sustainability-models',
        language: 'Python',
        secondaryLanguage: 'SQL',
        repoType: 'Monorepo',
        cloudRegion: 'us-west-2 (Oregon)',
        pue: 1.14,
        score: 78.2,
        totalEnergyKwh: 2840,
        avoidableWasteKwh: 134,
        co2KgYr: 294.0,
        sciGPer1kReq: 1.64,
        sqaleEdrPct: 4.5,
        critical: 0,
        high: 5,
        medium: 9,
        low: 6
      },
      {
        name: 'acme/finops-chargeback-api',
        language: 'TypeScript',
        secondaryLanguage: 'SQL',
        repoType: 'Single Repo',
        cloudRegion: 'us-east-1 (Virginia)',
        pue: 1.24,
        score: 80.5,
        totalEnergyKwh: 1760,
        avoidableWasteKwh: 82,
        co2KgYr: 178.0,
        sciGPer1kReq: 1.44,
        sqaleEdrPct: 3.6,
        critical: 0,
        high: 4,
        medium: 7,
        low: 5
      }
    ]
  },
  {
    id: 28,
    name: 'Legacy Strangler Guild',
    lead: 'Mark Evans',
    spaceKey: 'STRANGLER',
    languages: ['Java', 'C#', 'TypeScript'],
    memberCount: 5,
    co2SavedMultiplier: 2.8,
    repos: [
      {
        name: 'acme/soap-rest-adapter',
        language: 'Java',
        secondaryLanguage: 'XML',
        repoType: 'Monorepo',
        cloudRegion: 'us-east-1 (Virginia)',
        pue: 1.24,
        score: 68.4,
        totalEnergyKwh: 4120,
        avoidableWasteKwh: 218,
        co2KgYr: 486.0,
        sciGPer1kReq: 2.42,
        sqaleEdrPct: 7.2,
        critical: 2,
        high: 8,
        medium: 13,
        low: 8
      },
      {
        name: 'acme/monolith-cdc-bridge',
        language: 'C#',
        secondaryLanguage: 'SQL',
        repoType: 'Single Repo',
        cloudRegion: 'ap-southeast-1 (Singapore)',
        pue: 1.32,
        score: 71.2,
        totalEnergyKwh: 3480,
        avoidableWasteKwh: 184,
        co2KgYr: 412.0,
        sciGPer1kReq: 2.11,
        sqaleEdrPct: 6.1,
        critical: 1,
        high: 7,
        medium: 11,
        low: 7
      }
    ]
  }
];

function buildMembers(teamId: number, lead: string, count: number): TeamMember[] {
  const members: TeamMember[] = [
    {
      id: `m-${teamId}-0`,
      name: lead,
      email: `${lead.toLowerCase().replace(/[^a-z]+/g, '.')}@acme.io`,
      role: 'Staff Engineer'
    }
  ];

  for (let i = 1; i < count; i++) {
    const fn = FIRST_NAMES[(teamId * 3 + i) % FIRST_NAMES.length]!;
    const ln = LAST_NAMES[(teamId * 5 + i * 2) % LAST_NAMES.length]!;
    const fullName = `${fn} ${ln}`;
    if (fullName === lead) continue;
    members.push({
      id: `m-${teamId}-${i}`,
      name: fullName,
      email: `${fn.toLowerCase()}.${ln.toLowerCase()}@acme.io`,
      role: TEAM_ROLES[i % TEAM_ROLES.length]!
    });
  }
  return members;
}

function buildFindingsForRepo(spec: SeedRepoSpec): {
  findings: SustainabilityFinding[];
  topFiles: OffendingFile[];
  topRules: OffendingRule[];
} {
  const findings: SustainabilityFinding[] = [];
  const severitiesToEmit: SeverityLevel[] = [
    ...Array<SeverityLevel>(spec.critical).fill('CRITICAL'),
    ...Array<SeverityLevel>(spec.high).fill('HIGH'),
    ...Array<SeverityLevel>(spec.medium).fill('MEDIUM'),
    ...Array<SeverityLevel>(spec.low).fill('LOW')
  ];

  const fileMap = new Map<string, OffendingFile>();
  const ruleMap = new Map<string, OffendingRule>();

  severitiesToEmit.forEach((sev, idx) => {
    const candidates = RULE_TEMPLATES.filter((r) => r.severity === sev);
    const tpl = candidates[idx % candidates.length] ?? RULE_TEMPLATES[idx % RULE_TEMPLATES.length]!;
    const filePath = tpl.filePattern(spec.language);
    const row = 18 + ((idx * 17) % 140);
    const col = 2 + ((idx * 5) % 24);

    findings.push({
      id: `${spec.name}-f-${idx + 1}`,
      severity: sev,
      ruleId: tpl.ruleId,
      ruleName: tpl.ruleName,
      location: `${filePath}:${row}:${col}`,
      suggestedFix: tpl.fix
    });

    const existingFile = fileMap.get(filePath);
    if (existingFile) {
      existingFile.issues += 1;
      existingFile.energyWasteKwh = Number((existingFile.energyWasteKwh + tpl.kwhEach * 0.45).toFixed(1));
      existingFile.co2ImpactKg = Number((existingFile.energyWasteKwh * 0.52).toFixed(1));
    } else {
      const energy = Number((tpl.kwhEach * 0.65).toFixed(1));
      fileMap.set(filePath, {
        filePath,
        issues: 1,
        energyWasteKwh: energy,
        co2ImpactKg: Number((energy * 0.52).toFixed(1)),
        topSeverity: sev
      });
    }

    const existingRule = ruleMap.get(tpl.ruleId);
    if (existingRule) {
      existingRule.count += 1;
      existingRule.energyImpactKwh = Number((existingRule.energyImpactKwh + tpl.kwhEach * 0.5).toFixed(1));
    } else {
      ruleMap.set(tpl.ruleId, {
        ruleId: tpl.ruleId,
        ruleName: tpl.ruleName,
        count: 1,
        energyImpactKwh: Number((tpl.kwhEach * 0.7).toFixed(1)),
        severity: sev
      });
    }
  });

  // Ensure at least 10 entries in topFiles & topRules when viewing modals
  const extraFiles: OffendingFile[] = [
    { filePath: 'src/api/server.ts', issues: 2, energyWasteKwh: 3.4, co2ImpactKg: 1.8, topSeverity: 'MEDIUM' },
    { filePath: 'src/cache/serializer.rs', issues: 2, energyWasteKwh: 2.9, co2ImpactKg: 1.5, topSeverity: 'MEDIUM' },
    { filePath: 'src/events/bus.rs', issues: 2, energyWasteKwh: 2.5, co2ImpactKg: 1.3, topSeverity: 'HIGH' },
    { filePath: 'infra/terraform/alb.tf', issues: 1, energyWasteKwh: 1.9, co2ImpactKg: 1.0, topSeverity: 'LOW' },
    { filePath: 'src/config/loader.ts', issues: 1, energyWasteKwh: 1.4, co2ImpactKg: 0.7, topSeverity: 'LOW' },
    { filePath: 'src/metrics/histogram.ts', issues: 1, energyWasteKwh: 1.1, co2ImpactKg: 0.6, topSeverity: 'LOW' }
  ];
  for (const ef of extraFiles) {
    if (fileMap.size >= 10) break;
    if (!fileMap.has(ef.filePath)) fileMap.set(ef.filePath, ef);
  }

  for (const tpl of RULE_TEMPLATES) {
    if (ruleMap.size >= 10) break;
    if (!ruleMap.has(tpl.ruleId)) {
      ruleMap.set(tpl.ruleId, {
        ruleId: tpl.ruleId,
        ruleName: tpl.ruleName,
        count: 1,
        energyImpactKwh: Number((tpl.kwhEach * 0.4).toFixed(1)),
        severity: tpl.severity
      });
    }
  }

  const topFiles = [...fileMap.values()].sort((a, b) => b.energyWasteKwh - a.energyWasteKwh);
  const topRules = [...ruleMap.values()].sort((a, b) => b.energyImpactKwh - a.energyImpactKwh);

  return { findings, topFiles, topRules };
}

export function buildSeedDataset(): {
  teams: TeamSummary[];
  repositories: RepositoryRecord[];
} {
  const repositories: RepositoryRecord[] = [];
  const teams: TeamSummary[] = [];

  for (const teamSpec of SEED_TEAMS) {
    const teamRepos: RepositoryRecord[] = [];

    for (const rSpec of teamSpec.repos) {
      const totalIssues = rSpec.critical + rSpec.high + rSpec.medium + rSpec.low;
      const severity: SeverityBreakdown = {
        critical: rSpec.critical,
        high: rSpec.high,
        medium: rSpec.medium,
        low: rSpec.low,
        total: totalIssues
      };
      const policy = evaluateQualityGate(
        rSpec.score,
        rSpec.sciGPer1kReq,
        rSpec.critical,
        rSpec.sqaleEdrPct
      );
      const gate = deriveGateStatus(policy);
      const grade = computeEcoGrade(rSpec.score);
      const wasteCostUsd = calculateWasteCostUsd(rSpec.avoidableWasteKwh);
      const savedKwh = Math.round(rSpec.totalEnergyKwh * 0.16);
      const impact = calculateRealWorldImpact(
        savedKwh,
        rSpec.co2KgYr * 2.1,
        rSpec.totalEnergyKwh * 1.9,
        `CCF PUE ${rSpec.pue.toFixed(2)} + ARM64`
      );
      const { findings, topFiles, topRules } = buildFindingsForRepo(rSpec);

      const repoRecord: RepositoryRecord = {
        id: rSpec.name,
        name: rSpec.name,
        teamId: teamSpec.id,
        teamName: teamSpec.name,
        url: `https://github.com/${rSpec.name}`,
        language: rSpec.language,
        secondaryLanguage: rSpec.secondaryLanguage,
        repoType: rSpec.repoType,
        defaultBranch: 'main',
        cloudRegion: rSpec.cloudRegion,
        pue: rSpec.pue,
        score: rSpec.score,
        grade,
        gate,
        totalEnergyKwh: rSpec.totalEnergyKwh,
        avoidableWasteKwh: rSpec.avoidableWasteKwh,
        wasteCostUsd,
        co2KgYr: rSpec.co2KgYr,
        sciGPer1kReq: rSpec.sciGPer1kReq,
        sqaleEdrPct: rSpec.sqaleEdrPct,
        openIssues: totalIssues,
        severity,
        trends: buildTrends(rSpec.score, rSpec.avoidableWasteKwh, rSpec.co2KgYr, rSpec.sciGPer1kReq),
        realWorldImpact: impact,
        qualityGatePolicy: policy,
        scanComparison: {
          cacheHitPct: gate === 'PASSED' ? 94 : 86,
          totalIssues,
          issuesDelta: gate === 'PASSED' ? -3 : 2,
          resolvedIssues: gate === 'PASSED' ? 4 : 1,
          newlyAdded: gate === 'PASSED' ? 1 : 3,
          filesChanged: 14,
          filesReanalyzed: 6,
          energyImpactKwh: gate === 'PASSED' ? -120 : 48,
          co2ImpactKg: gate === 'PASSED' ? -18.4 : 9.2,
          prevScore: Number((rSpec.score - (gate === 'PASSED' ? 3.2 : -1.4)).toFixed(1)),
          currScore: rSpec.score,
          sqaleEdrPct: rSpec.sqaleEdrPct,
          sqaleGrade: computeEcoGrade(100 - rSpec.sqaleEdrPct * 6)
        },
        topOffendingFiles: topFiles,
        topOffendingRules: topRules,
        findings
      };

      teamRepos.push(repoRecord);
      repositories.push(repoRecord);
    }

    const avgScore = Number(
      (teamRepos.reduce((acc, r) => acc + r.score, 0) / teamRepos.length).toFixed(1)
    );
    const totalWasteKwh = teamRepos.reduce((acc, r) => acc + r.avoidableWasteKwh, 0);
    const totalWasteCostUsd = calculateWasteCostUsd(totalWasteKwh);
    const totalCo2Emissions = Number(
      teamRepos.reduce((acc, r) => acc + r.co2KgYr, 0).toFixed(1)
    );
    const avgSci = Number(
      (teamRepos.reduce((acc, r) => acc + r.sciGPer1kReq, 0) / teamRepos.length).toFixed(2)
    );
    const avgSqaleEdr = Number(
      (teamRepos.reduce((acc, r) => acc + r.sqaleEdrPct, 0) / teamRepos.length).toFixed(1)
    );
    const teamSeverity: SeverityBreakdown = teamRepos.reduce(
      (acc, r) => ({
        critical: acc.critical + r.severity.critical,
        high: acc.high + r.severity.high,
        medium: acc.medium + r.severity.medium,
        low: acc.low + r.severity.low,
        total: acc.total + r.severity.total
      }),
      { critical: 0, high: 0, medium: 0, low: 0, total: 0 }
    );
    const allPassed = teamRepos.every((r) => r.gate === 'PASSED');
    const co2SavedKgYr = Math.round(totalCo2Emissions * teamSpec.co2SavedMultiplier * 0.45);
    const teamTotalEnergy = teamRepos.reduce((acc, r) => acc + r.totalEnergyKwh, 0);
    const members = buildMembers(teamSpec.id, teamSpec.lead, teamSpec.memberCount);

    teams.push({
      id: teamSpec.id,
      slug: encodeURIComponent(teamSpec.name),
      name: teamSpec.name,
      lead: teamSpec.lead,
      confluenceUrl: `https://acme.atlassian.net/wiki/spaces/${teamSpec.spaceKey}/pages/${104000 + teamSpec.id * 317}`,
      languages: teamSpec.languages,
      members,
      membersCount: members.length,
      reposCount: teamRepos.length,
      score: avgScore,
      grade: computeEcoGrade(avgScore),
      gate: allPassed ? 'PASSED' : 'FAILED',
      avoidableWasteKwh: totalWasteKwh,
      wasteCostUsd: totalWasteCostUsd,
      co2SavedKgYr,
      co2EmissionsKgYr: totalCo2Emissions,
      sciGPer1kReq: avgSci,
      sqaleEdrPct: avgSqaleEdr,
      severity: teamSeverity,
      trends: buildTrends(avgScore, totalWasteKwh, totalCo2Emissions, avgSci),
      realWorldImpact: calculateRealWorldImpact(
        Math.round(teamTotalEnergy * 0.19),
        co2SavedKgYr,
        teamTotalEnergy * 2.1,
        'CCF PUE 1.14 + Graviton'
      )
    });
  }

  return { teams, repositories };
}

export function deriveOverviewFromState(
  teams: TeamSummary[],
  repositories: RepositoryRecord[]
): OverviewSummary {
  const teamsCount = teams.length;
  const reposCount = repositories.length;
  const avgScore = reposCount
    ? Number((repositories.reduce((acc, r) => acc + r.score, 0) / reposCount).toFixed(1))
    : 0;
  const avoidableWasteKwh = repositories.reduce((acc, r) => acc + r.avoidableWasteKwh, 0);
  const wasteCostUsd = calculateWasteCostUsd(avoidableWasteKwh);
  const co2EmissionsKgYr = Math.round(repositories.reduce((acc, r) => acc + r.co2KgYr, 0));
  const sciGPer1kReq = reposCount
    ? Number((repositories.reduce((acc, r) => acc + r.sciGPer1kReq, 0) / reposCount).toFixed(2))
    : 0;
  const passedGatesCount = repositories.filter((r) => r.gate === 'PASSED').length;
  const qualityGatePassRate = reposCount
    ? Number(((passedGatesCount / reposCount) * 100).toFixed(1))
    : 0;

  const severity: SeverityBreakdown = repositories.reduce(
    (acc, r) => ({
      critical: acc.critical + r.severity.critical,
      high: acc.high + r.severity.high,
      medium: acc.medium + r.severity.medium,
      low: acc.low + r.severity.low,
      total: acc.total + r.severity.total
    }),
    { critical: 0, high: 0, medium: 0, low: 0, total: 0 }
  );

  const totalSavedKwh = repositories.reduce(
    (acc, r) => acc + Math.round(r.totalEnergyKwh * 0.16),
    0
  );
  const totalVcpuSaved = repositories.reduce(
    (acc, r) => acc + r.realWorldImpact.vcpuHoursSaved,
    0
  );

  return {
    organizationName: 'acme',
    ecoScore: avgScore,
    grade: computeEcoGrade(avgScore),
    avoidableWasteKwh,
    wasteCostUsd,
    co2EmissionsKgYr,
    sciGPer1kReq,
    teamsCount,
    reposCount,
    passedGatesCount,
    qualityGatePassRate,
    realWorldImpact: calculateRealWorldImpact(
      totalSavedKwh,
      co2EmissionsKgYr,
      totalVcpuSaved,
      'CCF PUE 1.14 + Graviton'
    ),
    severity,
    trends: buildTrends(avgScore, avoidableWasteKwh, co2EmissionsKgYr, sciGPer1kReq)
  };
}

export { CLOUD_REGIONS };
