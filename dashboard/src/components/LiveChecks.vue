<script setup lang="ts">
import { onMounted, onUnmounted, ref, shallowRef } from 'vue';
import { createRealtimeClient, QueryRefreshController, type LiveQueryState } from '@neon/realtime/client';
import { ApiError, type RealtimeCheck } from '@/api/client';
import { useTelemetryStore } from '@/stores/telemetry';

const props = defineProps<{ url: string; sessionId: string }>();
const store = useTelemetryStore();
const api = store.buildAuthenticatedClient();
const rows = shallowRef<readonly RealtimeCheck[]>([]);
const status = ref<LiveQueryState['status']>('connecting');
const labels = {
  connecting: 'Connecting…', live: 'Live', stale: 'Updates delayed',
  error: 'Live updates stopped', closed: 'Disconnected'
};
let dispose = () => {};

async function connect() {
  dispose();
  status.value = 'connecting';
  const abort = new AbortController();
  const { signal } = abort;
  let client: ReturnType<typeof createRealtimeClient> | undefined;
  let refresh: QueryRefreshController<RealtimeCheck> | undefined;
  function stop() {
    abort.abort();
    refresh?.stop();
    client?.close();
    rows.value = [];
  }
  dispose = stop;
  function fail() {
    if (signal.aborted) return;
    stop();
    status.value = 'error';
  }
  async function seal() {
    try {
      return await api.getLiveChecks(props.sessionId, signal);
    } catch (error) {
      if (error instanceof ApiError && [401, 403].includes(error.status)) fail();
      throw error;
    }
  }
  try {
    const query = await seal();
    if (signal.aborted) return;
    client = createRealtimeClient({ url: props.url, logLevel: 'silent' });
    const subscription = client.subscribe(query);
    subscription.onChange(snapshot => {
      if (signal.aborted) return;
      status.value = snapshot.status;
      rows.value = snapshot.data ?? [];
    });
    subscription.onStateChange(state => {
      if (state.status === 'error') fail();
    });
    refresh = new QueryRefreshController({
      query, subscription, refreshQuery: seal,
      renewSubscription: next => subscription.renew(next),
      onRefreshExhausted: fail
    });
    refresh.start();
  } catch {
    fail();
  }
}
onMounted(connect);
onUnmounted(() => dispose());
</script>

<template>
  <section class="panel" aria-labelledby="checks-heading">
    <div class="toolbar">
      <h2 id="checks-heading">Database checks</h2>
      <span class="status" role="status">{{ labels[status] }}</span>
      <button v-if="status === 'error'" @click="connect">Reconnect</button>
    </div>
    <p v-if="status === 'live' && !rows.length">Waiting for the first check.</p>
    <ul aria-live="polite">
      <li v-for="row in rows" :key="row.id" class="toolbar">
        <time :datetime="row.created_at.toISOString()">{{ row.created_at.toLocaleString() }}</time>
        <code>{{ row.id }}</code>
      </li>
    </ul>
  </section>
</template>
