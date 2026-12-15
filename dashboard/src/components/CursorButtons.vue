<script setup lang="ts">
defineProps<{ previous: boolean; next?: number | string | null; busy?: boolean }>();
defineEmits<{ back: []; forward: [] }>();
</script>
<template>
  <div v-if="previous || next" class="toolbar">
    <button :disabled="!previous || busy" @click="$emit('back')">Previous</button>
    <button :disabled="!next || busy" @click="$emit('forward')">Next</button>
  </div>
</template>
