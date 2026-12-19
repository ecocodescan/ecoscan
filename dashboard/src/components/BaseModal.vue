<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch, nextTick } from 'vue';

const props = withDefaults(
  defineProps<{
    open: boolean;
    titleId: string;
    maxWidthClass?: string;
  }>(),
  {
    maxWidthClass: 'max-w-lg'
  }
);

const emit = defineEmits<{
  close: [];
}>();

const dialog = ref<HTMLElement>();
let previous: HTMLElement | null;
const controls = () => Array.from(dialog.value?.querySelectorAll<HTMLElement>(
  'button:enabled, a[href], input:enabled, select:enabled, textarea:enabled, [tabindex="0"]'
) ?? []);
watch(() => props.open, async (open) => {
  if (!open) { previous?.focus(); return; }
  previous = document.activeElement as HTMLElement | null;
  await nextTick();
  (controls()[0] ?? dialog.value)?.focus();
}, { immediate: true });

function handleKeydown(event: KeyboardEvent) {
  if (props.open && event.key === 'Tab') {
    const items = controls();
    const first = items[0] ?? dialog.value;
    const last = items.at(-1) ?? dialog.value;
    if (!items.length || document.activeElement === (event.shiftKey ? first : last)) {
      event.preventDefault();
      (event.shiftKey ? last : first)?.focus();
    }
  }
  if (event.key === 'Escape' && props.open) {
    emit('close');
  }
}

onMounted(() => {
  document.addEventListener('keydown', handleKeydown);
});

onBeforeUnmount(() => {
  if (props.open) previous?.focus();
  document.removeEventListener('keydown', handleKeydown);
});
</script>

<template>
  <div
    v-if="open"
    class="fixed inset-0 z-50 bg-light-inverse-surface/40 flex items-center justify-center p-gutter-md"
    @click.self="emit('close')"
  >
    <div
      ref="dialog"
      tabindex="-1"
      role="dialog"
      aria-modal="true"
      :aria-labelledby="titleId"
      data-component-id="modal-standard"
      data-component-type="modal"
      data-component-variant="standard"
      class="bg-light-surface-container-lowest text-light-on-surface rounded-lg border border-light-outline-variant shadow-xl p-0 w-full max-h-[calc(100dvh-2rem)] overflow-y-auto"
      :class="maxWidthClass"
    >
      <slot />
    </div>
  </div>
</template>
