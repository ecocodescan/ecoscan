<script setup lang="ts">
defineProps<{ busy: boolean; error?: Error | null; empty?: boolean }>();
defineEmits<{ retry: [] }>();
</script>
<template>
  <p v-if="error" role="alert">
    {{ error.message }} <button class="action" @click="$emit('retry')">Retry</button>
  </p>
  <p v-else-if="busy" role="status">Loading…</p>
  <p v-else-if="empty" role="status">No matching records.</p>
</template>
