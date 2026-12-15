import { computed, ref, watch, type Ref } from 'vue';
import { useQuery } from '@tanstack/vue-query';
import { useTelemetryStore } from '@/stores/telemetry';
import type { Operation } from './operations';
import type { Params } from './client';

export { queries } from './cache';

export function useDebounced(input: Ref<string>) {
  const value = ref(input.value.trim());
  watch(input, (text, _, cleanup) => {
    const timer = setTimeout(() => {
      value.value = text.trim();
    }, 300);
    cleanup(() => clearTimeout(timer));
  });
  return value;
}

export function useResource<T>(
  op: () => Operation,
  args: () => Params,
  demo: () => T,
  enabled = () => true
) {
  const store = useTelemetryStore();
  const key = computed(
    () => [store.userSession.organization, store.userSession.email, op(), args()] as const
  );
  const query = useQuery<T>({
    queryKey: key,
    enabled: computed(() => enabled() && store.dataMode === 'api' && store.userSession.authenticated),
    queryFn: ({ signal, queryKey }) => {
      const resource = queryKey[2] as Operation;
      const parameters = queryKey[3] as Params;
      return store.buildAuthenticatedClient().operation<T>(resource, parameters, undefined, signal);
    }
  });
  return {
    data: computed(() =>
      enabled() ? (store.dataMode === 'mock' ? demo() : query.data.value) : undefined
    ),
    busy: query.isFetching,
    error: query.error,
    retry: () =>
      store.dataMode === 'api' && enabled() && store.userSession.authenticated
        ? query.refetch()
        : undefined
  };
}
