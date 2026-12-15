<script setup lang="ts">
import { RouterLink } from 'vue-router';
import { useTelemetryStore } from '@/stores/telemetry';

export interface BreadcrumbItem {
  label: string;
  to?: string;
}

defineProps<{
  items: BreadcrumbItem[];
}>();

const store = useTelemetryStore();
</script>

<template>
  <div class="flex flex-wrap items-center justify-between gap-gutter-md">
    <nav
      data-component-id="breadcrumb-with-icon"
      data-component-type="breadcrumb"
      data-component-variant="with-icon"
      aria-label="Breadcrumb"
    >
      <ol class="flex flex-wrap items-center gap-gutter-sm text-body-sm font-body">
        <li
          v-for="(item, index) in items"
          :key="`${item.label}-${index}`"
          :aria-current="index === items.length - 1 ? 'page' : undefined"
          class="flex items-center gap-gutter-sm"
        >
          <RouterLink
            v-if="item.to && index < items.length - 1"
            :to="item.to"
            class="inline-flex items-center gap-gutter-sm text-light-primary font-bold hover:underline"
          >
            <span
              v-if="index === 0"
              class="material-symbols-outlined material-symbols-filled text-title-md"
              aria-hidden="true"
            >
              home
            </span>
            <span>{{ item.label }}</span>
          </RouterLink>
          <span
            v-else
            class="inline-flex items-center gap-gutter-sm text-light-on-surface font-bold"
          >
            <span
              v-if="index === 0"
              class="material-symbols-outlined material-symbols-filled text-title-md text-light-primary"
              aria-hidden="true"
            >
              home
            </span>
            <span>{{ item.label }}</span>
          </span>
          <span
            v-if="index < items.length - 1"
            class="font-bold text-light-on-surface-variant"
            aria-hidden="true"
          >
            &gt;
          </span>
        </li>
      </ol>
    </nav>

    <button
      type="button"
      data-testid="a11y-toggle"
      role="switch"
      :aria-checked="store.highContrast"
      class="inline-flex items-center gap-gutter-sm px-gutter-md py-gutter-xs rounded-full border border-light-outline-variant bg-light-surface-container-lowest text-light-on-surface hover:bg-light-surface-container-low font-label text-label-sm transition-colors duration-state-change"
      @click="store.toggleHighContrast()"
    >
      <span class="material-symbols-outlined text-title-md text-light-primary" aria-hidden="true">
        accessibility_new
      </span>
      <span class="font-semibold">
        {{ store.highContrast ? 'Accessibility: ON' : 'Accessibility: OFF' }}
      </span>
      <span
        class="w-8 h-4 rounded-full p-0.5 flex items-center transition-colors duration-state-change"
        :class="
          store.highContrast
            ? 'bg-light-on-surface border-2 border-light-on-surface'
            : 'bg-light-surface-container-high border border-light-outline-variant'
        "
      >
        <span
          class="w-3 h-3 rounded-full transition-transform duration-state-change"
          :class="
            store.highContrast
              ? 'bg-warning-container translate-x-3.5'
              : 'bg-light-on-surface-variant'
          "
        />
      </span>
    </button>
  </div>
</template>
