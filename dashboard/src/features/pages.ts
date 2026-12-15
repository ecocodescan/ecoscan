import { computed, ref, watch } from 'vue';
import { useResource } from '@/api/queries';
import type { Operation } from '@/api/operations';
import type { Params } from '@/api/client';
export interface Page<T> {
  items: T[];
  nextAfter?: number | null;
  nextCursor?: string | null;
}
export function usePages<T>(
  op: () => Operation,
  args: () => Params,
  demo: () => Iterable<T>,
  enabled = () => true,
  cursor = false
) {
  const positions = ref<(string | number)[]>([]);
  const page = computed(() => positions.value.at(-1));
  const limit = 25;
  watch(
    () => JSON.stringify([op(), args()]),
    () => {
      positions.value = [];
    },
    { flush: 'sync' }
  );
  const resource = useResource<Page<T>>(
    op,
    () => ({ ...args(), limit, [cursor ? 'cursor' : 'after']: page.value }),
    () => {
      const items: T[] = [];
      const start = Number(page.value || 0);
      let index = 0;
      for (const item of demo()) {
        if (index++ < start) continue;
        if (items.length === limit) return { items, nextAfter: start + limit };
        items.push(item);
      }
      return { items, nextAfter: null };
    },
    enabled
  );
  const next = computed(() => resource.data.value?.nextAfter ?? resource.data.value?.nextCursor);
  const repeated = computed(() => !!next.value && positions.value.includes(next.value));
  function forward() {
    if (next.value && !repeated.value) positions.value.push(next.value);
  }
  return {
    ...resource,
    forward,
    back: () => positions.value.pop(),
    previous: computed(() => positions.value.length > 0),
    next: computed(() => (repeated.value ? null : next.value)),
    error: computed(() =>
      repeated.value ? new Error('Repeated page cursor. Refresh this list.') : resource.error.value
    )
  };
}
