import { estimate, type Inputs, type Breakdown } from './sci';
export interface Sample extends Inputs {
  repository: string;
  boundary: string;
  measuredAt: string;
  windowStart?: string;
  energySource?: string;
  energyErrorKwh?: number;
  intensitySource: string;
  sourceId: string;
  breakdown: Breakdown;
}
export function reductions(a: Sample, b: Sample) {
  if (
    !a.windowStart ||
    !b.windowStart ||
    !a.energySource ||
    a.energySource !== b.energySource ||
    a.repository !== b.repository ||
    a.boundary !== b.boundary ||
    a.intensitySource !== b.intensitySource ||
    a.energyErrorKwh == null ||
    b.energyErrorKwh == null ||
    !(
      Date.parse(a.windowStart) < Date.parse(a.measuredAt) &&
      Date.parse(a.measuredAt) <= Date.parse(b.windowStart) &&
      Date.parse(b.windowStart) < Date.parse(b.measuredAt)
    )
  )
    return;
  const energy = 1000 * (a.energyKwh / a.requests - b.energyKwh / b.requests);
  const error = 1000 * (a.energyErrorKwh / a.requests + b.energyErrorKwh / b.requests);
  const carbon = estimate(a).sciGPer1kReq - estimate(b).sciGPer1kReq;
  return { energy, error, carbon };
}
