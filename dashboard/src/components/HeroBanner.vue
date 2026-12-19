<script setup lang="ts">
withDefaults(
  defineProps<{
    bannerLabel: string;
    title: string;
    subtitle: string;
    compact?: boolean;
    spacious?: boolean;
  }>(),
  {
    compact: false
  }
);
</script>

<template>
  <section
    :aria-label="bannerLabel"
    class="hero relative overflow-hidden rounded-lg bg-gradient-to-r from-light-primary to-light-primary-container text-light-on-primary px-gutter-xl flex flex-wrap items-center justify-between gap-gutter-md shadow-sm"
    :class="compact ? 'py-8 min-h-[132px]' : 'py-10 min-h-[156px]'"
  >
    <div
      class="banner-orb-1 pointer-events-none absolute -right-8 -top-12 w-64 h-64 rounded-full border-2 border-light-on-primary/40 bg-light-on-primary/10"
      aria-hidden="true"
    />
    <div
      class="banner-orb-2 pointer-events-none absolute right-24 -bottom-16 w-48 h-48 rounded-full border-2 border-light-on-primary/35 bg-light-on-primary/10"
      aria-hidden="true"
    />
    <div
      class="banner-orb-1 pointer-events-none absolute right-64 top-2 w-24 h-24 rounded-full border border-light-on-primary/35 bg-light-on-primary/15"
      aria-hidden="true"
    />
    <div
      class="banner-orb-2 pointer-events-none absolute right-96 -bottom-6 w-28 h-28 rounded-full border border-light-on-primary/30 bg-light-on-primary/10"
      aria-hidden="true"
    />
    <div
      class="banner-orb-1 pointer-events-none absolute right-14 bottom-5 w-12 h-12 rounded-full bg-light-on-primary/25"
      aria-hidden="true"
    />
    <div
      class="banner-orb-2 pointer-events-none absolute right-48 top-5 w-8 h-8 rounded-full bg-light-on-primary/20"
      aria-hidden="true"
    />

    <div class="relative z-10 flex flex-col min-w-0 break-words"
      :class="[spacious ? 'gap-gutter-sm' : 'gap-gutter-xs', { 'w-full': !$slots.actions }]">
      <div class="flex flex-wrap items-center gap-gutter-sm">
        <h1
          class="font-headline text-headline-lg font-bold text-light-on-primary tracking-tight"
          data-design-text-token="headline-lg"
        >
          {{ title }}
        </h1>
        <slot name="meta" />
      </div>
      <p class="font-body text-body-md text-light-on-primary/90" data-design-text-token="body-md">
        {{ subtitle }}
      </p>
    </div>

    <div v-if="$slots.actions" class="relative z-10 flex flex-wrap items-center gap-gutter-sm">
      <slot name="actions" />
    </div>
  </section>
</template>
