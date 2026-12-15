export interface Inputs {
  energyKwh: number;
  gridGPerKwh: number;
  embodiedG: number;
  requests: number;
}
export function estimate(input: Inputs) {
  const { energyKwh, gridGPerKwh, embodiedG, requests } = input;
  if (
    ![energyKwh, gridGPerKwh, embodiedG, requests].every((n) => Number.isFinite(n) && n >= 0) ||
    requests < 1
  )
    throw new RangeError('Invalid scenario inputs');
  const operationalG = energyKwh * gridGPerKwh;
  return { operationalG, embodiedG, sciGPer1kReq: ((operationalG + embodiedG) * 1000) / requests };
}
export function compare(a: Inputs, b: Inputs) {
  const baseline = estimate(a),
    candidate = estimate(b);
  return { baseline, candidate, deltaGPer1kReq: candidate.sciGPer1kReq - baseline.sciGPer1kReq };
}
export interface Breakdown {
  scannerVersion?: string;
  methodologyVersion?: string;
  provenance?: Record<string, unknown>;
  operationalG?: number;
  embodiedG?: number;
  sciGPer1kReq?: number;
  model?: {
    profile: string;
    pue: number;
    annualRequests: number;
    operationalKwh: number;
    gridGPerKwh: number;
  };
}
