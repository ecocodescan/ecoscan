import { computed } from 'vue';
import { useTelemetryStore } from '@/stores/telemetry';
export function useAccess() {
  const store = useTelemetryStore();
  const can = (...roles: string[]) =>
    store.dataMode === 'mock' || roles.includes(store.userSession.role);
  const admin = computed(() => can('org_admin', 'platform_admin'));
  const exceptions = computed(() => admin.value || can('team_lead', 'sustainability_manager'));
  const review = computed(() => exceptions.value || can('developer'));
  const audit = computed(() => admin.value || can('security_auditor'));
  const govern = computed(() => admin.value || can('sustainability_manager'));
  return { admin, exceptions, review, audit, govern };
}
