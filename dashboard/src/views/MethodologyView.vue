<script setup lang="ts">
import EnergyMethodologyContent from '@/components/EnergyMethodologyContent.vue';
import { RouterLink } from 'vue-router';
import AppShell from '@/components/AppShell.vue';
</script>

<template>
  <AppShell active-nav="overview" :dimmed-main="true">
      <div role="dialog" aria-modal="true" aria-labelledby="modal-calc-page-title" data-component-id="modal-standard" data-component-type="modal" data-component-variant="standard" class="bg-light-surface-container-lowest text-light-on-surface rounded-lg border border-light-outline-variant shadow-xl w-full max-w-lg overflow-hidden">
        <header class="px-gutter-lg py-gutter-md border-b border-light-outline-variant flex items-center justify-between">
          <div class="flex items-center gap-gutter-sm">
            <span class="w-8 h-8 rounded-full bg-success-container text-on-success-container flex items-center justify-center shrink-0">
              <span class="material-symbols-outlined text-title-md" aria-hidden="true">calculate</span>
            </span>
            <h1 id="modal-calc-page-title" class="font-headline text-headline-md font-bold text-light-on-surface" data-design-text-token="headline-md">Energy Calculation Methodology</h1>
          </div>
          <RouterLink to="/" aria-label="Close methodology view" class="w-8 h-8 rounded text-light-on-surface-variant hover:bg-light-surface-container flex items-center justify-center">
            <span class="material-symbols-outlined text-title-md" aria-hidden="true">close</span>
          </RouterLink>
        </header>

        <EnergyMethodologyContent />
        <footer class="px-gutter-lg py-gutter-md border-t border-light-outline-variant bg-light-surface-container-low flex items-center justify-between gap-gutter-sm">
          <div class="flex items-center gap-gutter-sm font-label text-label-sm text-light-on-surface-variant">
            <a href="https://www.iso.org/standard/86612.html" target="_blank" rel="noopener noreferrer" class="hover:text-light-primary hover:underline">ISO/IEC 21031</a>
            <span>·</span>
            <a href="https://greensoftware.foundation/" target="_blank" rel="noopener noreferrer" class="hover:text-light-primary hover:underline">GSF</a>
          </div>
          <RouterLink to="/" class="px-gutter-md py-gutter-sm rounded bg-light-primary text-light-on-primary font-label text-label-lg font-bold hover:bg-light-primary-container transition-colors">Got it</RouterLink>
        </footer>
      </div>
  </AppShell>
</template>
