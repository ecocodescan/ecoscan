import { reactive } from 'vue';
import type { Router } from 'vue-router';

// Keep diagnostics local. Do not retain URLs, query values, request bodies or exception text.
export const diagnostics = reactive({
  errors: 0,
  navigations: 0,
  lastNavigationMs: 0,
  largestPaintMs: 0
});
export function enableDiagnostics(router: Router) {
  let start = 0;
  router.beforeEach(() => {
    start = performance.now();
  });
  router.afterEach((_to, _from, failure) => {
    if (failure || !start) return;
    diagnostics.navigations++;
    diagnostics.lastNavigationMs = Math.round(performance.now() - start);
  });
  const count = () => {
    diagnostics.errors++;
  };
  window.addEventListener('error', count);
  window.addEventListener('unhandledrejection', count);
  if (
    typeof PerformanceObserver !== 'undefined' &&
    PerformanceObserver.supportedEntryTypes.includes('largest-contentful-paint')
  ) {
    new PerformanceObserver((list) => {
      for (const entry of list.getEntries()) diagnostics.largestPaintMs = Math.round(entry.startTime);
    }).observe({ type: 'largest-contentful-paint', buffered: true });
  }
}
