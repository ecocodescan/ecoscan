<script setup lang="ts">
withDefaults(
  defineProps<{
    wordmarkTone?: 'primary' | 'inverse';
  }>(),
  {
    wordmarkTone: 'primary'
  }
);
</script>

<template>
  <span class="inline-flex items-center gap-gutter-sm">
    <svg
      class="w-9 h-9 shrink-0"
      viewBox="0 0 36 36"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      aria-hidden="true"
    >
      <path d="M18 18 L18 2 A16 16 0 0 0 2 18 Z" fill="#004526" />
      <path d="M18 18 L34 18 A16 16 0 0 0 18 2 Z" fill="#92D5A8" />
      <path d="M18 18 L18 34 A16 16 0 0 0 34 18 Z" fill="#1B5E3A" />
      <path d="M18 18 L2 18 A16 16 0 0 0 18 34 Z" fill="#C1FFD3" />
      <circle cx="18" cy="18" r="5" fill="#FFFFFF" />
      <circle cx="18" cy="18" r="2.5" fill="#004526" />
    </svg>
    <span
      class="font-headline text-headline-lg tracking-tight lowercase"
      :class="wordmarkTone === 'inverse' ? 'text-light-on-primary' : 'text-light-primary'"
      data-design-text-token="headline-lg"
    >
      ecoscan
    </span>
  </span>
</template>
