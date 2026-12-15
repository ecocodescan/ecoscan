<script setup lang="ts">
import { computed } from 'vue';
import { useTelemetryStore } from '@/stores/telemetry';
import type { SeverityLevel } from '@/types/telemetry';

const props = defineProps<{
  severity: SeverityLevel;
}>();

const store = useTelemetryStore();

const styleSpec = computed(() => {
  if (store.highContrast) {
    switch (props.severity) {
      case 'CRITICAL':
        return { pill: 'bg-[#F3E3E8] text-[#5C122B] border border-[#7A1F3D]', dot: '#7F1D1D' };
      case 'HIGH':
        return { pill: 'bg-[#F3E3E8] text-[#5C122B] border border-[#7A1F3D]', dot: '#7A1F3D' };
      case 'MEDIUM':
        return { pill: 'bg-[#F3ECE1] text-[#4A2800] border border-[#6B3A00]', dot: '#6B3A00' };
      default:
        return { pill: 'bg-[#E2EBF5] text-[#002F5E] border border-[#004488]', dot: '#004488' };
    }
  }

  switch (props.severity) {
    case 'CRITICAL':
      return { pill: 'bg-[#FEE2E2] text-[#7F1D1D]', dot: '#7F1D1D' };
    case 'HIGH':
      return { pill: 'bg-[#FEE2E2] text-[#991B1B]', dot: '#EF4444' };
    case 'MEDIUM':
      return { pill: 'bg-[#FFEDD5] text-[#9A3412]', dot: '#F97316' };
    default:
      return { pill: 'bg-[#FEF9C3] text-[#854D0E]', dot: '#FACC15' };
  }
});
</script>

<template>
  <span
    class="inline-flex items-center gap-1.5 px-gutter-sm py-0.5 rounded-full font-label text-label-sm font-bold"
    :class="styleSpec.pill"
  >
    <span
      class="w-2 h-2 rounded-full shrink-0"
      :style="{ backgroundColor: styleSpec.dot }"
      aria-hidden="true"
    />
    <span>{{ severity }}</span>
  </span>
</template>
