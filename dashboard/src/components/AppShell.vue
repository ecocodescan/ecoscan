<script setup lang="ts">
import Workspace from '@/features/navigation/Workspace.vue';
import AppFooter from '@/components/AppFooter.vue';
import AppHeader from '@/components/AppHeader.vue';
import EnergyMethodologyModal from '@/components/EnergyMethodologyModal.vue';
import { useTelemetryStore } from '@/stores/telemetry';

defineProps<{
  activeNav?: 'overview' | 'leaderboard' | 'teams' | 'repositories';
  dimmedMain?: boolean;
}>();

const store = useTelemetryStore();
</script>

<template>
  <div class="min-h-screen flex flex-col">
    <a
      href="#main-content"
      class="sr-only focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-50 focus:px-4 focus:py-2 focus:bg-light-on-surface focus:text-on-success focus:font-bold focus:rounded focus:border-2 focus:border-warning"
    >
      Skip to main content
    </a>

    <div id="sr-live-region" class="sr-only" aria-live="polite" aria-atomic="true">
      {{ store.srAnnouncement }}
    </div>

    <AppHeader :active-nav="activeNav" />

    <main
      id="main-content"
      tabindex="-1"
      class="flex-1"
      :class="
        dimmedMain
          ? 'bg-light-inverse-surface/25 flex items-center justify-center px-page-margin py-gutter-xl'
          : 'max-w-7xl w-full mx-auto px-page-margin py-gutter-lg flex flex-col gap-gutter-lg'
      "
    >
      <Workspace v-if="$route.meta.workspace" />
      <p v-if="store.lastError" role="alert" class="p-4 rounded border border-light-error">
        {{ store.lastError }}
        <button type="button" class="underline" @click="$router.go(0)">Retry</button>
      </p>
      <slot v-else />
    </main>

    <AppFooter />
    <EnergyMethodologyModal />
  </div>
</template>
