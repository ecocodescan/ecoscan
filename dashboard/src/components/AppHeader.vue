<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue';
import { RouterLink, useRoute, useRouter } from 'vue-router';
import EcoScanLogo from '@/components/EcoScanLogo.vue';
import { useTelemetryStore } from '@/stores/telemetry';

const props = withDefaults(
  defineProps<{
    activeNav?: 'overview' | 'leaderboard' | 'teams' | 'repositories';
  }>(),
  {
    activeNav: undefined
  }
);

const emit = defineEmits<{
  openMethodology: [];
  signOut: [];
}>();

const route = useRoute();
const router = useRouter();
const store = useTelemetryStore();

const menuOpen = ref(false);
const menuContainerRef = ref<HTMLElement | null>(null);
const menuTriggerRef = ref<HTMLButtonElement | null>(null);

const currentNav = computed(() => {
  if (props.activeNav) return props.activeNav;
  return (route.meta.nav as string | undefined) ?? 'overview';
});

const isMockDataMode = computed(() => store.dataMode === 'mock');

const navItems = [
  { key: 'overview', label: 'Overview', to: '/' },
  { key: 'leaderboard', label: 'Leaderboard', to: '/leaderboard' },
  { key: 'teams', label: 'Teams', to: '/teams' },
  { key: 'repositories', label: 'Repositories', to: '/repositories' }
] as const;

function focusItem(index: number) {
  const items = menuContainerRef.value?.querySelectorAll<HTMLElement>('[role="menuitem"]');
  if (items?.length) items[(index + items.length) % items.length]?.focus();
}

async function openMenu(index = 0) {
  menuOpen.value = true;
  await nextTick();
  if (menuOpen.value) focusItem(index);
}

function navigateMenu(event: KeyboardEvent) {
  if (event.key === 'Tab') {
    void nextTick(() => closeMenu());
    return;
  }
  const items = menuContainerRef.value?.querySelectorAll<HTMLElement>('[role="menuitem"]');
  if (!items) return;
  const index = Array.from(items).findIndex((item) => item === event.target);
  const targets: Record<string, number> = { ArrowDown: index + 1, ArrowUp: index - 1, Home: 0, End: -1 };
  if (Object.hasOwn(targets, event.key)) {
    event.preventDefault();
    focusItem(targets[event.key]!);
  }
}

function closeMenu(restoreFocus = false) {
  menuOpen.value = false;
  if (restoreFocus) {
    menuTriggerRef.value?.focus();
  }
}

function handleOpenMethodology() {
  closeMenu(true);
  store.methodologyModalOpen = true;
  emit('openMethodology');
}

async function handleSignOut() {
  closeMenu();
  await store.signOutAsync();
  emit('signOut');
  await router.push('/login');
}

function handleOutsideClick(event: MouseEvent) {
  if (!menuOpen.value) return;
  const target = event.target as Node | null;
  if (menuContainerRef.value && target && !menuContainerRef.value.contains(target)) {
    closeMenu();
  }
}

function handleEscape(event: KeyboardEvent) {
  if (event.key === 'Escape' && menuOpen.value) {
    closeMenu(true);
  }
}

onMounted(() => {
  document.addEventListener('click', handleOutsideClick);
  document.addEventListener('keydown', handleEscape);
});

onBeforeUnmount(() => {
  document.removeEventListener('click', handleOutsideClick);
  document.removeEventListener('keydown', handleEscape);
});
</script>

<template>
  <header
    class="sticky top-0 z-30 bg-light-surface-container-lowest border-b border-light-outline-variant"
  >
    <div
      class="max-w-7xl mx-auto px-page-margin min-h-16 py-2 flex flex-wrap lg:grid lg:grid-cols-12 items-center justify-between gap-gutter-md"
    >
      <div class="lg:col-span-3 flex items-center">
        <RouterLink to="/" aria-label="EcoScan Overview Home">
          <EcoScanLogo wordmark-tone="primary" />
        </RouterLink>
      </div>

      <nav
        aria-label="Primary Navigation"
        class="lg:col-span-6 flex flex-wrap items-center justify-center gap-gutter-xs"
      >
        <RouterLink
          v-for="item in navItems"
          :key="item.key"
          :to="item.to"
          :aria-current="currentNav === item.key ? 'page' : undefined"
          class="px-gutter-md py-gutter-sm rounded-full font-label text-label-lg transition-all duration-state-change hover:scale-105"
          :class="
            currentNav === item.key
              ? 'bg-light-primary text-light-on-primary shadow-sm'
              : 'text-light-on-surface-variant hover:bg-light-surface-variant hover:text-light-primary'
          "
        >
          <span data-design-text-token="label-lg">{{ item.label }}</span>
        </RouterLink>

        <!-- Light-orange Live with Mock Data indicator directly after Repositories -->
        <span
          v-if="isMockDataMode"
          data-testid="mock-live-badge"
          role="status"
          aria-label="Live with Mock Data"
          :title="'Demo data · ' + store.teams.length + ' teams'"
          class="inline-flex items-center gap-1.5 ml-gutter-xs px-2.5 py-1 rounded-full bg-[#FFEAD5] border border-[#FDBA74] text-[#9A3412] font-label text-label-sm font-bold whitespace-nowrap shadow-sm"
        >
          <span class="w-2 h-2 rounded-full bg-[#F97316] animate-pulse shrink-0" aria-hidden="true" />
          <span>Live with Mock Data</span>
        </span>
      </nav>

      <div ref="menuContainerRef" class="lg:col-span-3 flex justify-end relative">
        <button
          ref="menuTriggerRef"
          type="button"
          data-testid="user-menu-btn"
          :aria-expanded="menuOpen"
          aria-haspopup="menu"
          class="flex items-center gap-gutter-sm p-1 pr-gutter-sm rounded-full border border-light-outline-variant bg-light-surface-container-lowest hover:bg-light-surface-container-low transition-colors duration-state-change"
          @click="menuOpen ? closeMenu() : openMenu()"
          @keydown.down.prevent="openMenu()"
          @keydown.up.prevent="openMenu(-1)"
        >
          <span
            class="w-8 h-8 rounded-full bg-success-container/60 border border-light-primary/30 text-light-primary font-label text-label-sm font-bold inline-flex items-center justify-center shrink-0"
            aria-hidden="true"
          >
            {{ store.userSession.initials }}
          </span>
          <span class="font-label text-label-lg text-light-on-surface" data-design-text-token="label-lg">
            {{ store.userSession.name }}
          </span>
          <span
            class="material-symbols-outlined text-title-md text-light-on-surface-variant"
            aria-hidden="true"
          >
            expand_more
          </span>
        </button>

        <div
          v-show="menuOpen"
          role="menu"
          aria-label="User options"
          @keydown="navigateMenu"
          data-testid="user-menu-dropdown"
          class="absolute right-0 top-12 w-56 bg-light-surface-container-lowest border border-light-outline-variant rounded-md shadow-lg py-gutter-xs z-40"
        >
          <div class="px-gutter-md py-gutter-sm border-b border-light-outline-variant">
            <p class="font-label text-label-lg text-light-on-surface" data-design-text-token="label-lg">
              {{ store.userSession.name }}
            </p>
            <p
              class="font-body text-body-sm text-light-on-surface-variant"
              data-design-text-token="body-sm"
            >
              {{ store.userSession.role }} · {{ store.userSession.organization }}
            </p>
          </div>
          <button
            type="button"
            role="menuitem"
            tabindex="-1"
            class="w-full text-left flex items-center gap-gutter-sm px-gutter-md py-gutter-sm text-body-sm text-light-on-surface hover:bg-light-surface-container-low"
            @click="handleOpenMethodology"
          >
            <span class="material-symbols-outlined text-title-md text-light-primary" aria-hidden="true">
              calculate
            </span>
            <span data-design-text-token="body-sm">Energy Methodology</span>
          </button>
          <button
            type="button"
            role="menuitem"
            tabindex="-1"
            class="w-full text-left flex items-center gap-gutter-sm px-gutter-md py-gutter-sm text-body-sm text-light-error hover:bg-light-error-container/40"
            @click="handleSignOut"
          >
            <span class="material-symbols-outlined text-title-md" aria-hidden="true">logout</span>
            <span data-design-text-token="body-sm">Sign Out</span>
          </button>
        </div>
      </div>
    </div>
  </header>
</template>
