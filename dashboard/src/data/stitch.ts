import { buildSeedDataset, CLOUD_REGIONS, type SeedTeamSpec } from './mockTelemetry';

// Stitch uses independent totals on each artboard. Keep one owner and one scan
// per service here and let the normal telemetry rollups drive every screen.
type Service = [
  name: string, language: string, score: number, energyKwh: number, wasteKwh: number,
  co2Kg: number, sci: number, debtPct: number, critical: number, high: number, medium: number, low: number
];
type Team = [name: string, lead: string, members: number, services: Service[]];

const teams: Team[] = [
  ["Green Platform", "Liam O'Connor", 8, [
    ["eco-gateway", "Go", 94.1, 980, 22, 48.2, 0.52, 1.0, 0, 1, 2, 1],
    ["green-scheduler", "Rust", 92.4, 310, 28, 61.5, 0.53, 1.0, 0, 1, 3, 2],
    ["carbon-sdk", "TypeScript", 90.2, 289, 34, 71.0, 0.77, 1.3, 0, 1, 3, 4],
    ["node-exporter", "Go", 88.1, 438, 36, 73.7, 0.96, 2.1, 0, 1, 4, 5],
  ]],
  ["Core Checkout", "Mateo Silva", 10, [
    ["payment-gateway", "Rust", 89.6, 2140, 38, 111.3, 0.94, 1.8, 0, 3, 5, 4],
    ["checkout-api", "Java", 90.2, 3820, 45, 140.5, 1.15, 2.4, 0, 3, 6, 3],
    ["order-orchestrator", "Java", 88.5, 1503, 56, 248.5, 1.18, 3.1, 0, 2, 8, 9],
    ["cart-service", "Go", 90.1, 777, 46, 122.6, 0.92, 4.3, 0, 1, 3, 4],
  ]],
  ["Data Pipeline", "Amina Hassan", 6, [
    ["sci-calculator", "TypeScript", 84.8, 380, 52, 104.1, 0.85, 2.9, 0, 3, 5, 4],
    ["embodied-estimator", "Python", 87.6, 930, 69, 178.9, 1.25, 2.9, 0, 3, 7, 5],
    ["carbon-etl", "Python", 89.8, 1345, 127, 318.8, 0.99, 2.5, 0, 6, 10, 7],
  ]],
  ["Web Storefront", "Sofia Rossi", 7, [
    ["web-storefront", "TypeScript", 85.9, 1120, 46, 94.2, 0.68, 2.6, 0, 1, 5, 3],
    ["storefront-bff", "TypeScript", 84.4, 1506, 134, 252.5, 0.83, 2.3, 0, 2, 6, 5],
    ["product-search", "Go", 79.6, 1296, 100, 325.5, 1.45, 3.2, 0, 3, 9, 7],
  ]],
  ["Mobile Experience", "Tariq Al-Mansoor", 6, [
    ["mobile-sync", "Go", 79.5, 1406, 129, 178.6, 1.4, 2.8, 0, 4, 7, 5],
    ["push-adapter", "Java", 84.9, 599, 64, 149.3, 0.9, 3.1, 0, 3, 7, 3],
    ["mobile-shell", "TypeScript", 82.6, 1947, 142, 414.0, 1.25, 3.5, 0, 2, 5, 5],
  ]],
  ["Identity & Auth", "Claire Dubois", 5, [
    ["session-store", "Rust", 81.5, 830, 58, 129.7, 1.33, 2.6, 0, 2, 7, 3],
    ["account-service", "Java", 87.6, 646, 62, 119.8, 0.69, 1.5, 0, 2, 8, 8],
  ]],
  ["Edge Routing", "Soren Lindqvist", 6, [
    ["grid-intensity-api", "Go", 86.9, 543, 41, 84.0, 0.97, 1.6, 0, 2, 4, 3],
    ["region-router", "Go", 81.9, 541, 68, 132.4, 1.06, 2.4, 0, 2, 6, 4],
  ]],
  ["Observability", "Priya Nair", 7, [
    ["power-profiler", "Rust", 87.6, 323, 39, 79.4, 0.94, 2.6, 0, 2, 4, 1],
    ["pue-telemetry-agent", "Go", 84.1, 537, 55, 110.8, 0.88, 3.1, 0, 2, 7, 5],
    ["ebpf-cpu-probe", "Rust", 81, 859, 74, 148.6, 1.2, 2.2, 0, 2, 5, 4],
    ["log-sampler", "Go", 73.9, 1227, 118, 239.0, 1.8, 4.4, 0, 3, 11, 9],
  ]],
  ["Billing Engine", "Kenji Sato", 5, [
    ["energy-ledger", "TypeScript", 81.6, 831, 70, 140.1, 1.54, 2.7, 0, 3, 7, 6],
    ["cloud-cost-bridge", "TypeScript", 79.8, 685, 82, 164.0, 1.6, 4.4, 0, 2, 6, 6],
  ]],
  ["Search & Catalog", "Noah Patel", 6, [
    ["search-indexer", "Java", 87.9, 1686, 83, 289.6, 0.82, 2.0, 0, 7, 10, 11],
    ["product-catalog", "TypeScript", 79.7, 2450, 170, 434.0, 1.1, 2.8, 0, 2, 3, 3],
  ]],
  ["ML Inference", "Dr. Aris Thorne", 5, [
    ["ml-ranker", "Python", 74.2, 6410, 142, 340.0, 2.64, 3.8, 1, 7, 13, 8],
    ["gpu-idle-guard", "Python", 72.1, 994, 132, 269.4, 1.81, 4.9, 1, 5, 14, 10],
  ]],
  ["Media Transcoding", "Mei Lin", 5, [
    ["video-encoder", "Rust", 77.9, 881, 123, 231.6, 1.79, 4.2, 1, 3, 10, 10],
    ["thumbnail-worker", "Python", 74.2, 2326, 153, 516.8, 1.98, 5.6, 0, 1, 3, 4],
  ]],
  ["Developer Portal", "Hannah Kim", 5, [
    ["watt-meter-cli", "Rust", 85.4, 435, 48, 96.5, 1.05, 1.9, 0, 1, 3, 4],
    ["green-ci-runner", "Go", 78, 1262, 92, 186.2, 1.85, 4.6, 0, 3, 8, 8],
  ]],
  ["Batch Analytics", "David Park", 5, [
    ["batch-defer-worker", "Python", 80.4, 910, 78, 155.3, 1.14, 3.0, 0, 3, 8, 7],
  ]],
  ["Cloud Security", "Elena Vance", 6, [
    ["k8s-carbon-autoscaler", "Go", 86.2, 517, 45, 91.2, 1.03, 2.5, 0, 1, 6, 4],
    ["graviton-migrator", "Python", 83.5, 520, 58, 118.2, 1.21, 3.4, 0, 2, 5, 6],
    ["spot-instance-sync", "Python", 77.4, 894, 96, 194.8, 1.52, 3.6, 0, 6, 8, 8],
  ]],
  ["API Gateway", "Omar Farooq", 5, [
    ["idle-pod-reaper", "Go", 82.9, 447, 62, 125.0, 1.34, 3.4, 0, 3, 5, 7],
    ["api-rate-limiter", "Go", 83.6, 1161, 104, 251.8, 1.16, 2.2, 0, 2, 4, 2],
  ]],
  ["Event Bus", "Chloe Martin", 4, [
    ["carbon-webhook", "Go", 79.1, 1125, 85, 170.5, 1.61, 4.0, 0, 2, 6, 9],
    ["stream-router", "Java", 82.8, 960, 60, 177.0, 1.25, 2.8, 0, 2, 4, 4],
  ]],
  ["Notification Hub", "Lucas Meyer", 4, [
    ["email-dispatcher", "Go", 72.3, 1662, 146, 291.0, 1.64, 3.9, 1, 3, 13, 12],
    ["notification-preferences", "TypeScript", 78.0, 1235, 74, 220.1, 1.28, 2.7, 0, 3, 6, 4],
  ]],
  ["Feature Flags", "Zoe Chen", 3, [
    ["flag-evaluator", "Go", 74.5, 1411, 105, 328.4, 1.53, 4.2, 0, 5, 11, 8],
  ]],
  ["Audit Ledger", "Ethan Brooks", 5, [
    ["audit-ingest", "Java", 78.3, 727, 61, 187.9, 1.69, 4.5, 0, 4, 12, 7],
    ["retention-worker", "Python", 75.7, 2567, 169, 563.0, 2.02, 5.2, 0, 2, 7, 7],
  ]],
  ["Partner API", "Sara Lind", 4, [
    ["partner-portal", "TypeScript", 77.8, 922, 62, 198.4, 1.34, 3.7, 1, 5, 14, 9],
    ["partner-api", "Java", 80.0, 2472, 102, 372.4, 1.21, 3.5, 0, 4, 12, 9],
  ]],
  ["Fraud Detection", "Rajesh Iyer", 6, [
    ["risk-scoring", "Python", 81.9, 1307, 89, 339.5, 1.27, 2.7, 0, 5, 9, 7],
    ["payment-screening", "Rust", 83.3, 1326, 62, 234.9, 1.21, 2.7, 0, 3, 5, 6],
  ]],
  ["Inventory Sync", "Nora Jensen", 4, [
    ["inventory-reconciler", "Go", 71.4, 1045, 103, 243.1, 2.24, 4.2, 1, 3, 8, 9],
    ["stock-reservation", "Java", 71.6, 1251, 178, 344.4, 1.63, 3.2, 0, 6, 10, 9],
  ]],
  ["Geo Routing", "Samir Rao", 5, [
    ["egress-optimizer", "Go", 76.1, 1107, 105, 212.4, 1.85, 4.4, 1, 4, 7, 7],
    ["geofence-service", "Go", 81.3, 1343, 173, 304.1, 1.33, 3.0, 0, 3, 5, 7],
  ]],
  ["Design Systems", "Mina Cho", 4, [
    ["ui-components", "TypeScript", 72.1, 787, 82, 181.8, 2.24, 5.4, 1, 2, 8, 6],
    ["design-tokens", "TypeScript", 79.7, 1948, 173, 570.2, 1.48, 3.7, 0, 3, 5, 6],
  ]],
  ["Docs Engine", "Leo Costa", 3, [
    ["documentation-site", "TypeScript", 80.3, 2204, 182, 329.8, 1.37, 2.2, 0, 7, 12, 10],
  ]],
  ["Telemetry Core", "Anika Bose", 5, [
    ["metric-compactor", "Rust", 76.8, 1291, 101, 205.0, 1.27, 4.5, 0, 4, 12, 5],
    ["trace-aggregator", "Go", 73.6, 1439, 122, 247.5, 1.81, 4.5, 0, 4, 9, 13],
  ]],
  ["Cache Mesh", "Finn Murphy", 4, [
    ["memory-trimmer", "Rust", 75.5, 1167, 109, 220.1, 1.61, 3.9, 0, 4, 9, 7],
    ["cache-warmer", "TypeScript", 74.9, 910, 114, 231.6, 2.01, 5.2, 0, 5, 13, 6],
  ]],
  ["Storage Tiering", "Hana Novak", 5, [
    ["cold-tier-archiver", "Python", 72.9, 1054, 127, 258.2, 2.04, 3.9, 0, 4, 10, 11],
    ["object-mover", "Python", 80.0, 1315, 144, 362.1, 1.16, 3.4, 0, 2, 6, 5],
  ]],
  ["Compliance Ops", "Victor Hugo", 4, [
    ["compliance-checks", "Python", 78.1, 1071, 87, 279.5, 1.17, 4.3, 0, 2, 6, 6],
  ]],
  ["Sandbox Infra", "Yuki Tanaka", 4, [
    ["preview-environments", "Go", 71.9, 2612, 166, 454.5, 2.28, 4.4, 0, 3, 10, 11],
    ["sandbox-cleanup", "Python", 79.2, 652, 58, 132.3, 1.13, 3.8, 0, 4, 7, 7],
  ]],
  ["Legacy Bridge", "Mark Evans", 3, [
    ["monolith-adapter", "Java", 70.6, 1184, 144, 292.7, 2.33, 4.2, 1, 6, 13, 14],
  ]],
];
export function stitchDataset() {
  const specs: SeedTeamSpec[] = teams.map(([name, lead, memberCount, services], index) => ({
    id: index + 1, name, lead, memberCount,
    spaceKey: name.split(' ')[0]!.toUpperCase(),
    languages: [...new Set(services.map(service => service[1]))],
    co2SavedMultiplier: index === 0 ? 0.68 : 0.25 + (index % 5) * 0.05,
    repos: services.map(([service, language, score, totalEnergyKwh, avoidableWasteKwh,
      co2KgYr, sciGPer1kReq, sqaleEdrPct, critical, high, medium, low], i) => {
      const region = CLOUD_REGIONS[(index + i) % CLOUD_REGIONS.length]!;
      return {
        name: 'acme/' + service, language, score, totalEnergyKwh, avoidableWasteKwh,
        co2KgYr, sciGPer1kReq, sqaleEdrPct, critical, high, medium, low,
        secondaryLanguage: service === 'ml-ranker' ? 'CUDA' : service === 'web-storefront' ? 'Vue 3' : 'SQL',
        repoType: ['ml-ranker', 'web-storefront'].includes(service) ? 'Monorepo' : 'Single Repo',
        cloudRegion: region.region, pue: region.pue
      };
    })
  }));
  return buildSeedDataset(specs);
}
