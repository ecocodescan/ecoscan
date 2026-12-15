<script setup lang="ts">
import { computed } from 'vue';
import { buildPaginationItems } from '@/utils/calculations';

const props = withDefaults(
  defineProps<{
    currentPage: number;
    totalItems: number;
    perPage?: number;
    ariaLabel?: string;
    emptyLabel?: string;
  }>(),
  {
    perPage: 10,
    ariaLabel: 'Pagination',
    emptyLabel: 'No matching entries'
  }
);

const emit = defineEmits<{
  'update:currentPage': [page: number];
}>();

const totalPages = computed(() => Math.max(1, Math.ceil(props.totalItems / props.perPage)));
const pageNumber = computed(() => Math.min(totalPages.value, Math.max(1, props.currentPage)));
const startIdx = computed(() => (pageNumber.value - 1) * props.perPage);
const showingStart = computed(() => (props.totalItems === 0 ? 0 : startIdx.value + 1));
const showingEnd = computed(() => Math.min(startIdx.value + props.perPage, props.totalItems));
const pageItems = computed(() => buildPaginationItems(pageNumber.value, totalPages.value));

function goTo(page: number) {
  const clamped = Math.max(1, Math.min(totalPages.value, page));
  emit('update:currentPage', clamped);
}
</script>

<template>
  <nav
    :aria-label="ariaLabel"
    class="px-gutter-md py-gutter-sm border-t border-light-outline-variant bg-light-surface-container-low flex flex-wrap items-center justify-between gap-gutter-sm"
  >
    <span aria-live="polite" aria-atomic="true" data-testid="pagination-info" class="font-body text-body-sm text-light-on-surface-variant tabular-nums">
      {{
        totalItems > 0
          ? `Showing ${showingStart}–${showingEnd} of ${totalItems}`
          : emptyLabel
      }}
    </span>
    <div class="flex items-center gap-gutter-xs">
      <button
        type="button"
        data-testid="pagination-prev"
        :disabled="pageNumber <= 1"
        class="px-gutter-sm py-gutter-xs rounded border border-light-outline-variant bg-light-surface-container-lowest text-light-on-surface font-label text-label-sm hover:bg-light-surface-container disabled:opacity-50 disabled:cursor-not-allowed"
        @click="goTo(pageNumber - 1)"
      >
        Previous
      </button>

      <template v-for="(item, idx) in pageItems" :key="`pg-${item}-${idx}`">
        <span
          v-if="item === '...'"
          class="px-gutter-xs font-label text-label-sm text-light-on-surface-variant select-none"
        >
          …
        </span>
        <button
          v-else
          type="button"
          :disabled="totalItems === 0"
          :aria-current="item === pageNumber ? 'page' : undefined"
          class="px-gutter-sm py-gutter-xs rounded font-label text-label-sm transition-colors"
          :class="
            item === pageNumber
              ? 'bg-light-primary text-light-on-primary font-bold'
              : 'border border-light-outline-variant bg-light-surface-container-lowest text-light-on-surface hover:bg-success-container/45'
          "
          @click="goTo(item)"
        >
          {{ item }}
        </button>
      </template>

      <button
        type="button"
        data-testid="pagination-next"
        :disabled="pageNumber >= totalPages"
        class="px-gutter-sm py-gutter-xs rounded border border-light-outline-variant bg-light-surface-container-lowest text-light-on-surface font-label text-label-sm hover:bg-light-surface-container disabled:opacity-50 disabled:cursor-not-allowed"
        @click="goTo(pageNumber + 1)"
      >
        Next
      </button>
    </div>
  </nav>
</template>
