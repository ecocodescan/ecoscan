<script setup lang="ts">
import { ref, onErrorCaptured, watch } from 'vue';
import { useRoute } from 'vue-router';
import { diagnostics } from '@/features/diagnostics';
const failed = ref(false),
  route = useRoute();
watch(
  () => route.fullPath,
  () => {
    failed.value = false;
  }
);
onErrorCaptured(() => {
  diagnostics.errors++;
  failed.value = true;
  return false;
});
function reload() {
  window.location.reload();
}
</script>
<template>
  <main v-if="failed" class="panel" role="alert">
    <h1>This page could not be displayed</h1>
    <p>Reload to retrieve the latest version. Unsaved changes will be lost.</p>
    <button @click="reload">Reload page</button><RouterLink to="/">Return to overview</RouterLink>
  </main>
  <slot v-else />
</template>
