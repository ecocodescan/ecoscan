/** Only allow same-origin paths returned by the route guard. */
export function postAuthTarget(raw: unknown): string {
  if (typeof raw !== 'string' || !/^\/(?![\\/])/.test(raw) || /[\r\n\t]/.test(raw)) return '/';
  return raw;
}
