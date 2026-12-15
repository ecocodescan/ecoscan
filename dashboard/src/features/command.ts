import { ref } from 'vue';
import { queries } from '@/api/queries';
import type { Operation } from '@/api/operations';
import type { Params } from '@/api/client';
import { useTelemetryStore } from '@/stores/telemetry';
export function useCommand() {
  const store = useTelemetryStore();
  const pending = ref(false),
    error = ref(''),
    message = ref('');
  async function execute<T>(
    op: Operation,
    params: Params,
    body: unknown,
    demo: () => T,
    invalidate: Operation[] = []
  ) {
    if (pending.value) return;
    pending.value = true;
    error.value = message.value = '';
    try {
      const result =
        store.dataMode === 'mock'
          ? demo()
          : await store.buildAuthenticatedClient().operation<T>(op, params, body);
      if (invalidate.length) {
        await queries.invalidateQueries({
          predicate: (q) => invalidate.includes(q.queryKey[2] as Operation)
        });
        message.value = store.dataMode === 'mock' ? 'Updated in this demo.' : 'Changes saved.';
      }
      return result;
    } catch (e) {
      error.value = e instanceof Error ? e.message : 'Request failed';
    } finally {
      pending.value = false;
    }
  }
  return { pending, error, message, execute };
}
