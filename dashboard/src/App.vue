<script setup lang="ts">
import { onMounted, watch } from 'vue';
import { useRouter } from 'vue-router';
import RouteBoundary from '@/components/RouteBoundary.vue';
import { RouterView } from 'vue-router';
import { useTelemetryStore } from '@/stores/telemetry';

const store = useTelemetryStore();
const router = useRouter();
watch(
  () => store.userSession.authenticated,
  (active, wasActive) => {
    if (
      store.dataMode === 'api' &&
      !active &&
      wasActive &&
      router.currentRoute.value.meta.layout !== 'auth'
    ) {
      const redirect = router.currentRoute.value.fullPath;
      void router.replace({ name: 'login', query: { redirect } });
    }
  }
);

onMounted(() => {
  if (store.highContrast) {
    document.body.classList.add('a11y-high-contrast');
  }
  // Router guards restore API sessions before navigation.
});
</script>

<template>
  <RouteBoundary><RouterView /></RouteBoundary>
</template>
