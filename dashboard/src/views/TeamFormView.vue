<script setup lang="ts">
import { onMounted, reactive, ref, watch } from 'vue';
import { RouterLink, useRoute } from 'vue-router';
import AppShell from '@/components/AppShell.vue';
import BreadcrumbBar from '@/components/BreadcrumbBar.vue';
import HeroBanner from '@/components/HeroBanner.vue';
import { useTelemetryStore } from '@/stores/telemetry';
import type { RepoReference, TeamMember } from '@/types/telemetry';

interface EditableMember extends TeamMember {
  editing: boolean;
  draftName: string;
  draftEmail: string;
  draftRole: string;
}

interface EditableRepo extends RepoReference {
  editing: boolean;
  draftName: string;
  draftUrl: string;
  draftLanguage: string;
}

const route = useRoute();
const store = useTelemetryStore();

const mode = ref<'register' | 'update'>('register');
const selectedTeamId = ref<number>(store.teams[0]?.id ?? 1);
const feedbackMessage = ref('');
const errorMessage = ref('');
const submitting = ref(false);
const loadingTeam = ref(false);
const loadedId = ref<number>();
const lookup = ref('');
const searchNeeded = ref(false);
const matches = ref<{ name: string; id: number }[]>([]);
let generation = 0;
watch(
  [lookup, mode],
  ([text, currentMode], _, cleanup) => {
    if (currentMode !== 'update' || store.dataMode === 'mock' || !store.canManageTeams) return;
    const abort = new AbortController();
    const timer = setTimeout(async () => {
      try {
        const result = await store
          .buildAuthenticatedClient()
          .operation<{ items: { name: string; id: number }[]; total: number }>(
            'listTeams',
            { search: text, limit: 25 },
            undefined,
            abort.signal
          );
        if (abort.signal.aborted) return;
        if (!text) searchNeeded.value = result.total > result.items.length;
        matches.value = result.items;
        if (!selectedTeamId.value && result.items[0]) {
          selectedTeamId.value = result.items[0].id;
          await selectTeam(selectedTeamId.value);
        }
      } catch {
        if (!abort.signal.aborted) errorMessage.value = 'Unable to search teams';
      }
    }, 300);
    cleanup(() => {
      clearTimeout(timer);
      abort.abort();
    });
  },
  { immediate: true }
);
async function selectTeam(id: number) {
  if (store.dataMode === 'mock') {
    populateFromTeamId(id);
    return;
  }
  loadedId.value = undefined;
  const request = ++generation;
  loadingTeam.value = true;
  await store.fetchTeamDetailAsync(id);
  if (request !== generation) return;
  loadingTeam.value = false;
  if (store.lastError || mode.value !== 'update') return;
  const t = store.teams.find((row) => row.id === id);
  if (!t || t.reposCount !== store.getRepositoriesForTeam(id).length) {
    errorMessage.value = 'Team details are incomplete. Reload before editing.';
    return;
  }
  loadedId.value = id;
  populateFromTeamId(id);
}

const formState = reactive({
  name: '',
  lead: '',
  confluenceUrl: ''
});

const newLanguage = ref('');
const activeLanguages = ref<string[]>(['Go', 'TypeScript']);

const newMember = reactive({
  name: '',
  email: '',
  role: 'Staff Engineer'
});

function defaultMockMembers(): EditableMember[] {
  if (store.dataMode !== 'mock') return [];
  return [
    {
      id: 'm-new-1',
      name: 'Maya Lin',
      email: 'maya.lin@acme.io',
      role: 'Staff Engineer',
      editing: false,
      draftName: 'Maya Lin',
      draftEmail: 'maya.lin@acme.io',
      draftRole: 'Staff Engineer'
    },
    {
      id: 'm-new-2',
      name: 'Lucas Weber',
      email: 'lucas.weber@acme.io',
      role: 'Platform SRE',
      editing: false,
      draftName: 'Lucas Weber',
      draftEmail: 'lucas.weber@acme.io',
      draftRole: 'Platform SRE'
    }
  ];
}

function defaultMockRepos(): EditableRepo[] {
  if (store.dataMode !== 'mock') return [];
  return [
    {
      name: 'acme/eco-api',
      url: 'https://github.com/acme/eco-api',
      language: 'Go',
      editing: false,
      draftName: 'acme/eco-api',
      draftUrl: 'https://github.com/acme/eco-api',
      draftLanguage: 'Go'
    },
    {
      name: 'acme/carbon-sdk',
      url: 'https://github.com/acme/carbon-sdk',
      language: 'TypeScript',
      editing: false,
      draftName: 'acme/carbon-sdk',
      draftUrl: 'https://github.com/acme/carbon-sdk',
      draftLanguage: 'TypeScript'
    }
  ];
}

const activeMembers = ref<EditableMember[]>(defaultMockMembers());

const newRepo = reactive({
  name: '',
  url: '',
  language: ''
});
const activeRepos = ref<EditableRepo[]>(defaultMockRepos());

function populateFromTeamId(teamId: number) {
  const team =
    store.teams.find((t) => t.id === teamId) ?? (store.dataMode === 'mock' ? store.teams[0] : undefined);
  if (!team) return;
  selectedTeamId.value = team.id;
  formState.name = team.name;
  formState.lead = team.lead;
  formState.confluenceUrl = team.confluenceUrl;
  activeLanguages.value = [...team.languages];
  activeMembers.value = team.members.map((m) => ({
    ...m,
    editing: false,
    draftName: m.name,
    draftEmail: m.email,
    draftRole: m.role
  }));
  const teamRepos = store.getRepositoriesForTeam(team.id);
  activeRepos.value = teamRepos.map((r) => ({
    name: r.name,
    url: r.url,
    language: r.language,
    editing: false,
    draftName: r.name,
    draftUrl: r.url,
    draftLanguage: r.language
  }));
}

function setMode(nextMode: 'register' | 'update', teamId?: number) {
  mode.value = nextMode;
  feedbackMessage.value = '';
  if (nextMode === 'update') {
    if (store.dataMode === 'api' && !teamId) {
      selectedTeamId.value = 0;
      loadedId.value = undefined;
    } else void selectTeam(teamId ?? selectedTeamId.value);
  } else {
    formState.name = '';
    formState.lead = '';
    formState.confluenceUrl = '';
    activeLanguages.value = store.dataMode === 'mock' ? ['Go', 'TypeScript'] : [];
    activeMembers.value = defaultMockMembers();
    activeRepos.value = defaultMockRepos();
  }
}

function toggleMode() {
  setMode(mode.value === 'update' ? 'register' : 'update');
}

function addLanguage() {
  const val = newLanguage.value.trim();
  if (val && !activeLanguages.value.includes(val)) {
    activeLanguages.value.push(val);
    newLanguage.value = '';
  }
}

function removeLanguage(idx: number) {
  activeLanguages.value.splice(idx, 1);
}

function addMember() {
  const name = newMember.name.trim();
  const email = newMember.email.trim().toLowerCase();
  if (!name || !email) return;
  activeMembers.value.push({
    id: `m-${Date.now()}`,
    name,
    email,
    role: newMember.role,
    editing: false,
    draftName: name,
    draftEmail: email,
    draftRole: newMember.role
  });
  newMember.name = '';
  newMember.email = '';
}

function toggleMemberEdit(idx: number) {
  const m = activeMembers.value[idx];
  if (!m) return;
  m.editing = !m.editing;
  if (m.editing) {
    m.draftName = m.name;
    m.draftEmail = m.email;
    m.draftRole = m.role;
  }
}

function saveMemberEdit(idx: number) {
  const m = activeMembers.value[idx];
  if (!m) return;
  const name = m.draftName.trim();
  const email = m.draftEmail.trim().toLowerCase();
  if (!name || !email) return;
  m.name = name;
  m.email = email;
  m.role = m.draftRole.trim() || 'Engineer';
  m.editing = false;
}

function removeMember(idx: number) {
  activeMembers.value.splice(idx, 1);
}

function addRepo() {
  const name = newRepo.name.trim();
  if (!name) return;
  const url = newRepo.url.trim() || `https://github.com/${name}`;
  const language = newRepo.language.trim() || 'Go';
  activeRepos.value.push({
    name,
    url,
    language,
    editing: false,
    draftName: name,
    draftUrl: url,
    draftLanguage: language
  });
  newRepo.name = '';
  newRepo.url = '';
  newRepo.language = '';
}

function toggleRepoEdit(idx: number) {
  const r = activeRepos.value[idx];
  if (!r) return;
  r.editing = !r.editing;
  if (r.editing) {
    r.draftName = r.name;
    r.draftUrl = r.url;
    r.draftLanguage = r.language;
  }
}

function saveRepoEdit(idx: number) {
  const r = activeRepos.value[idx];
  if (!r) return;
  const name = r.draftName.trim();
  if (!name) return;
  r.name = name;
  r.url = r.draftUrl.trim() || `https://github.com/${name}`;
  r.language = r.draftLanguage.trim() || 'Go';
  r.editing = false;
}

function removeRepo(idx: number) {
  activeRepos.value.splice(idx, 1);
}

async function handleSubmit() {
  if (
    submitting.value ||
    loadingTeam.value ||
    (mode.value === 'update' && store.dataMode === 'api' && loadedId.value !== selectedTeamId.value)
  )
    return;
  const name = formState.name.trim();
  const lead = formState.lead.trim();
  if (!name || !lead) return;

  errorMessage.value = '';
  feedbackMessage.value = '';
  submitting.value = true;

  const payload = {
    name,
    lead,
    confluenceUrl: formState.confluenceUrl.trim(),
    languages: [...activeLanguages.value],
    members: activeMembers.value.map((m) => ({
      id: m.id,
      name: m.name,
      email: m.email,
      role: m.role
    })),
    repos: activeRepos.value.map((r) => ({
      name: r.name,
      url: r.url,
      language: r.language
    }))
  };

  try {
    if (mode.value === 'update') {
      await store.updateTeamAsync(selectedTeamId.value, payload);
      feedbackMessage.value = `${name} updated (${payload.members.length} members, ${payload.repos.length} repositories).`;
    } else {
      await store.registerTeamAsync(payload);
      feedbackMessage.value = `${name} registered (${payload.members.length} members, ${payload.repos.length} repositories).`;
    }
  } catch (err) {
    errorMessage.value = err instanceof Error ? err.message : 'Failed to persist team configuration.';
  } finally {
    submitting.value = false;
  }
}

function syncFromQuery() {
  const qMode = route.query.mode === 'update' ? 'update' : 'register';
  const qId = route.query.id ? Number(route.query.id) : undefined;
  setMode(qMode, qId);
}

onMounted(syncFromQuery);
watch(() => route.query, syncFromQuery);
watch(
  () => store.teams.length,
  () => {
    if (mode.value === 'update' && store.dataMode === 'mock') {
      const qId = route.query.id ? Number(route.query.id) : undefined;
      populateFromTeamId(qId ?? selectedTeamId.value);
    }
  }
);
</script>

<template>
  <AppShell active-nav="teams">
    <BreadcrumbBar
      :items="[
        { label: 'Overview', to: '/' },
        { label: 'Teams', to: '/teams' },
        { label: 'Register / Update Team' }
      ]"
    />

    <HeroBanner
      banner-label="Team Registration Banner"
      title="Register or Update Engineering Team"
      subtitle="Configure team ownership, engineers with roles, languages used, and GitHub service repositories."
    >
      <template #actions>
        <RouterLink
          to="/teams"
          class="inline-flex items-center gap-gutter-sm px-gutter-md py-gutter-sm rounded bg-light-surface-container-lowest text-light-primary font-label text-label-lg font-bold shadow-sm hover:bg-light-secondary-container transition-colors duration-state-change"
        >
          <span class="material-symbols-outlined text-title-md" aria-hidden="true">arrow_back</span>
          <span>Back to Teams</span>
        </RouterLink>
      </template>
    </HeroBanner>

    <section class="w-full" aria-label="Team Configuration Form">
      <div
        class="w-full bg-light-surface-container-lowest border border-light-outline-variant rounded-md shadow-sm overflow-hidden"
      >
        <div
          class="px-gutter-lg py-gutter-md border-b border-light-outline-variant flex flex-wrap items-center justify-between gap-gutter-md bg-light-surface-container-low"
        >
          <div>
            <h2
              class="font-headline text-headline-md text-light-on-surface"
              data-design-text-token="headline-md"
            >
              Team Configuration
            </h2>
            <p
              class="font-body text-body-sm text-light-on-surface-variant"
              data-design-text-token="body-sm"
            >
              Register a new team or update an existing team's members, languages, and services
            </p>
          </div>
          <button
            type="button"
            data-testid="mode-toggle-btn"
            class="inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-xs rounded border border-light-primary bg-light-surface-container-lowest text-light-primary hover:bg-success-container font-label text-label-sm font-bold transition-colors"
            @click="toggleMode"
          >
            <span class="material-symbols-outlined text-body-md" aria-hidden="true">swap_horiz</span>
            <span>{{ mode === 'update' ? 'Register New Team' : 'Update Existing Team' }}</span>
          </button>
        </div>

        <form class="p-gutter-lg flex flex-col gap-gutter-lg" @submit.prevent="handleSubmit">
          <div v-if="mode === 'update'" class="flex flex-col gap-gutter-xs">
            <input
              v-if="searchNeeded"
              v-model="lookup"
              placeholder="Search teams"
              aria-label="Search teams"
              maxlength="120"
            />
            <label for="select-existing-team" class="font-label text-label-lg text-light-on-surface">
              Select Team to Update
            </label>
            <select
              id="select-existing-team"
              v-model.number="selectedTeamId"
              class="rounded border-light-outline-variant bg-light-surface-container-lowest text-body-md focus:border-light-primary focus:ring-1 focus:ring-light-primary"
              @change="selectTeam(selectedTeamId)"
            >
              <option
                v-if="store.dataMode === 'api' && loadedId && !matches.some(t => t.id === loadedId)"
                :value="loadedId"
              >{{ formState.name }}</option>
              <option
                v-for="t in store.dataMode === 'api' ? matches : store.teams"
                :key="t.id"
                :value="t.id"
              >
                {{ t.name }}
              </option>
            </select>
          </div>

          <div class="grid grid-cols-1 md:grid-cols-3 gap-gutter-md">
            <div class="flex flex-col gap-gutter-xs">
              <label for="tf-name" class="font-label text-label-lg text-light-on-surface">
                Team Name
              </label>
              <input
                id="tf-name"
                v-model="formState.name"
                type="text"
                required
                placeholder="e.g. Cloud Security"
                class="rounded border-light-outline-variant bg-light-surface-container-lowest text-body-md focus:border-light-primary focus:ring-1 focus:ring-light-primary"
              />
            </div>
            <div class="flex flex-col gap-gutter-xs">
              <label for="tf-lead" class="font-label text-label-lg text-light-on-surface">
                Team Lead
              </label>
              <input
                id="tf-lead"
                v-model="formState.lead"
                type="text"
                required
                placeholder="e.g. Elena Vance"
                class="rounded border-light-outline-variant bg-light-surface-container-lowest text-body-md focus:border-light-primary focus:ring-1 focus:ring-light-primary"
              />
            </div>
            <div class="flex flex-col gap-gutter-xs">
              <label for="tf-confluence" class="font-label text-label-lg text-light-on-surface">
                Confluence Page
              </label>
              <input
                id="tf-confluence"
                v-model="formState.confluenceUrl"
                type="url"
                placeholder="https://acme.atlassian.net/wiki/spaces/GREEN/pages/..."
                class="rounded border-light-outline-variant bg-light-surface-container-lowest font-mono text-mono-sm focus:border-light-primary focus:ring-1 focus:ring-light-primary"
              />
            </div>
          </div>

          <!-- Languages Used -->
          <div class="flex flex-col gap-gutter-sm pt-gutter-sm border-t border-light-outline-variant">
            <div class="flex flex-wrap items-center justify-between gap-gutter-md">
              <div>
                <h3 class="font-headline text-title-md font-bold text-light-on-surface">
                  Languages Used
                </h3>
                <p class="font-body text-body-sm text-light-on-surface-variant">
                  Select or add primary programming languages for this team
                </p>
              </div>
              <div class="flex items-center gap-gutter-xs">
                <input
                  v-model="newLanguage"
                  type="text"
                  aria-label="Add language"
                  placeholder="Add language..."
                  class="w-36 rounded border-light-outline-variant bg-light-surface-container-lowest text-body-sm py-1 px-2.5 focus:border-light-primary focus:ring-1 focus:ring-light-primary"
                />
                <button
                  type="button"
                  class="px-gutter-sm py-1 rounded bg-light-primary text-light-on-primary font-label text-label-sm font-bold hover:bg-light-primary-container transition-colors"
                  @click="addLanguage"
                >
                  + Add
                </button>
              </div>
            </div>
            <div class="flex flex-wrap gap-gutter-xs">
              <span
                v-for="(lang, idx) in activeLanguages"
                :key="lang"
                class="inline-flex items-center gap-1.5 px-gutter-sm py-1 rounded-full bg-success-container text-on-success-container font-label text-label-sm font-bold"
              >
                <span>{{ lang }}</span>
                <button
                  type="button"
                  :aria-label="`Remove ${lang}`"
                  class="hover:text-light-error flex items-center"
                  @click="removeLanguage(idx)"
                >
                  <span class="material-symbols-outlined text-body-sm" aria-hidden="true">close</span>
                </button>
              </span>
            </div>
          </div>

          <!-- Team Members -->
          <div class="flex flex-col gap-gutter-sm pt-gutter-sm border-t border-light-outline-variant">
            <div>
              <h3 class="font-headline text-title-md font-bold text-light-on-surface">Team Members</h3>
              <p class="font-body text-body-sm text-light-on-surface-variant">
                Add engineers with email and role; edit any member's details or remove them
              </p>
            </div>

            <div
              class="grid grid-cols-1 md:grid-cols-12 gap-gutter-xs items-end bg-light-surface-container-low p-gutter-sm rounded border border-light-outline-variant"
            >
              <div class="md:col-span-4 flex flex-col gap-1">
                <label
                  for="add-member-name"
                  class="font-label text-label-sm text-light-on-surface-variant"
                >
                  Member Name
                </label>
                <input
                  id="add-member-name"
                  v-model="newMember.name"
                  type="text"
                  placeholder="e.g. Maya Lin"
                  class="rounded border-light-outline-variant bg-light-surface-container-lowest text-body-sm py-1.5"
                />
              </div>
              <div class="md:col-span-4 flex flex-col gap-1">
                <label
                  for="add-member-email"
                  class="font-label text-label-sm text-light-on-surface-variant"
                >
                  Email
                </label>
                <input
                  id="add-member-email"
                  v-model="newMember.email"
                  type="email"
                  placeholder="maya@acme.io"
                  class="rounded border-light-outline-variant bg-light-surface-container-lowest text-body-sm py-1.5"
                />
              </div>
              <div class="md:col-span-3 flex flex-col gap-1">
                <label
                  for="add-member-role"
                  class="font-label text-label-sm text-light-on-surface-variant"
                >
                  Role
                </label>
                <select
                  id="add-member-role"
                  v-model="newMember.role"
                  class="rounded border-light-outline-variant bg-light-surface-container-lowest text-body-sm py-1.5"
                >
                  <option value="Staff Engineer">Staff Engineer</option>
                  <option value="Backend Engineer">Backend Engineer</option>
                  <option value="Frontend Engineer">Frontend Engineer</option>
                  <option value="Platform SRE">Platform SRE</option>
                  <option value="Cloud Architect">Cloud Architect</option>
                </select>
              </div>
              <div class="md:col-span-1 flex justify-end">
                <button
                  type="button"
                  data-testid="add-member-btn"
                  class="w-full py-1.5 px-2 rounded bg-light-primary text-light-on-primary font-label text-label-sm font-bold hover:bg-light-primary-container transition-colors"
                  @click="addMember"
                >
                  Add
                </button>
              </div>
            </div>

            <div class="flex flex-col gap-gutter-xs">
              <div
                v-for="(m, idx) in activeMembers"
                :key="m.id"
                class="rounded border bg-light-surface-container-low"
                :class="
                  m.editing
                    ? 'border-light-primary p-gutter-sm'
                    : 'border-light-outline-variant px-gutter-md py-gutter-sm'
                "
              >
                <div
                  v-if="m.editing"
                  class="grid grid-cols-1 md:grid-cols-12 gap-gutter-xs items-center"
                >
                  <input
                    v-model="m.draftName"
                    type="text"
                    aria-label="Edit member name"
                    class="md:col-span-4 rounded border-light-outline-variant bg-light-surface-container-lowest text-body-sm py-1"
                  />
                  <input
                    v-model="m.draftEmail"
                    type="email"
                    aria-label="Edit member email"
                    class="md:col-span-4 rounded border-light-outline-variant bg-light-surface-container-lowest text-body-sm py-1"
                  />
                  <input
                    v-model="m.draftRole"
                    type="text"
                    aria-label="Edit member role"
                    class="md:col-span-2 rounded border-light-outline-variant bg-light-surface-container-lowest text-body-sm py-1"
                  />
                  <div class="md:col-span-2 flex items-center justify-end gap-1">
                    <button
                      type="button"
                      class="px-2 py-1 rounded bg-light-primary text-light-on-primary font-label text-label-sm font-bold"
                      @click="saveMemberEdit(idx)"
                    >
                      Save
                    </button>
                    <button
                      type="button"
                      class="px-2 py-1 rounded border border-light-outline-variant text-light-on-surface font-label text-label-sm"
                      @click="toggleMemberEdit(idx)"
                    >
                      Cancel
                    </button>
                  </div>
                </div>

                <div v-else class="flex flex-wrap items-center justify-between gap-gutter-sm">
                  <div class="flex flex-wrap items-center gap-gutter-md">
                    <span class="font-body text-body-sm font-bold text-light-on-surface">{{
                      m.name
                    }}</span>
                    <span class="font-mono text-mono-sm text-light-on-surface-variant">{{
                      m.email
                    }}</span>
                    <span
                      class="px-2 py-0.5 rounded-full bg-info-container text-on-info-container font-label text-label-sm font-bold"
                    >
                      {{ m.role }}
                    </span>
                  </div>
                  <div class="flex items-center gap-gutter-xs">
                    <button
                      type="button"
                      class="inline-flex items-center gap-1 px-2 py-1 rounded border border-light-outline-variant bg-light-surface-container-lowest text-light-primary font-label text-label-sm font-bold hover:bg-success-container"
                      @click="toggleMemberEdit(idx)"
                    >
                      <span class="material-symbols-outlined text-body-sm" aria-hidden="true">edit</span>
                      <span>Edit</span>
                    </button>
                    <button
                      type="button"
                      class="inline-flex items-center gap-1 px-2 py-1 rounded border border-light-outline-variant bg-light-surface-container-lowest text-light-error font-label text-label-sm font-bold hover:bg-light-error-container"
                      @click="removeMember(idx)"
                    >
                      <span class="material-symbols-outlined text-body-sm" aria-hidden="true"
                        >delete</span
                      >
                      <span>Delete</span>
                    </button>
                  </div>
                </div>
              </div>
            </div>
          </div>

          <!-- Repositories & Services -->
          <div class="flex flex-col gap-gutter-sm pt-gutter-sm border-t border-light-outline-variant">
            <div>
              <h3 class="font-headline text-title-md font-bold text-light-on-surface">
                Repositories &amp; Services
              </h3>
              <p class="font-body text-body-sm text-light-on-surface-variant">
                Attach service repositories with GitHub links; edit any repository's details or remove it
              </p>
            </div>

            <div
              class="grid grid-cols-1 md:grid-cols-12 gap-gutter-xs items-end bg-light-surface-container-low p-gutter-sm rounded border border-light-outline-variant"
            >
              <div class="md:col-span-4 flex flex-col gap-1">
                <label
                  for="add-repo-name"
                  class="font-label text-label-sm text-light-on-surface-variant"
                >
                  Service / Repo Name
                </label>
                <input
                  id="add-repo-name"
                  v-model="newRepo.name"
                  type="text"
                  placeholder="e.g. acme/eco-gateway"
                  class="rounded border-light-outline-variant bg-light-surface-container-lowest font-mono text-mono-sm py-1.5"
                />
              </div>
              <div class="md:col-span-5 flex flex-col gap-1">
                <label for="add-repo-url" class="font-label text-label-sm text-light-on-surface-variant">
                  GitHub Link
                </label>
                <input
                  id="add-repo-url"
                  v-model="newRepo.url"
                  type="url"
                  placeholder="https://github.com/acme/eco-gateway"
                  class="rounded border-light-outline-variant bg-light-surface-container-lowest font-mono text-mono-sm py-1.5"
                />
              </div>
              <div class="md:col-span-2 flex flex-col gap-1">
                <label
                  for="add-repo-lang"
                  class="font-label text-label-sm text-light-on-surface-variant"
                >
                  Language
                </label>
                <input
                  id="add-repo-lang"
                  v-model="newRepo.language"
                  type="text"
                  placeholder="Go"
                  class="rounded border-light-outline-variant bg-light-surface-container-lowest text-body-sm py-1.5"
                />
              </div>
              <div class="md:col-span-1 flex justify-end">
                <button
                  type="button"
                  data-testid="add-repo-btn"
                  class="w-full py-1.5 px-2 rounded bg-light-primary text-light-on-primary font-label text-label-sm font-bold hover:bg-light-primary-container transition-colors"
                  @click="addRepo"
                >
                  Add
                </button>
              </div>
            </div>

            <div class="flex flex-col gap-gutter-xs">
              <div
                v-for="(r, idx) in activeRepos"
                :key="`${r.name}-${idx}`"
                class="rounded border bg-light-surface-container-low"
                :class="
                  r.editing
                    ? 'border-light-primary p-gutter-sm'
                    : 'border-light-outline-variant px-gutter-md py-gutter-sm'
                "
              >
                <div
                  v-if="r.editing"
                  class="grid grid-cols-1 md:grid-cols-12 gap-gutter-xs items-center"
                >
                  <input
                    v-model="r.draftName"
                    type="text"
                    aria-label="Edit repository name"
                    class="md:col-span-4 rounded border-light-outline-variant bg-light-surface-container-lowest font-mono text-mono-sm py-1"
                  />
                  <input
                    v-model="r.draftUrl"
                    type="url"
                    aria-label="Edit repository URL"
                    class="md:col-span-4 rounded border-light-outline-variant bg-light-surface-container-lowest font-mono text-mono-sm py-1"
                  />
                  <input
                    v-model="r.draftLanguage"
                    type="text"
                    aria-label="Edit repository language"
                    class="md:col-span-2 rounded border-light-outline-variant bg-light-surface-container-lowest text-body-sm py-1"
                  />
                  <div class="md:col-span-2 flex items-center justify-end gap-1">
                    <button
                      type="button"
                      class="px-2 py-1 rounded bg-light-primary text-light-on-primary font-label text-label-sm font-bold"
                      @click="saveRepoEdit(idx)"
                    >
                      Save
                    </button>
                    <button
                      type="button"
                      class="px-2 py-1 rounded border border-light-outline-variant text-light-on-surface font-label text-label-sm"
                      @click="toggleRepoEdit(idx)"
                    >
                      Cancel
                    </button>
                  </div>
                </div>

                <div v-else class="flex flex-wrap items-center justify-between gap-gutter-sm">
                  <div class="flex flex-wrap items-center gap-gutter-md">
                    <span class="font-mono text-mono-sm font-bold text-light-on-surface">{{
                      r.name
                    }}</span>
                    <a
                      :href="r.url"
                      target="_blank"
                      rel="noopener noreferrer"
                      class="inline-flex items-center gap-1 font-mono text-mono-sm text-light-primary hover:underline"
                    >
                      <span>{{ r.url }}</span>
                      <span class="material-symbols-outlined text-body-sm" aria-hidden="true"
                        >open_in_new</span
                      >
                    </a>
                    <span
                      class="px-2 py-0.5 rounded-full bg-warning-container text-on-warning-container font-label text-label-sm font-bold"
                    >
                      {{ r.language }}
                    </span>
                  </div>
                  <div class="flex items-center gap-gutter-xs">
                    <button
                      type="button"
                      class="inline-flex items-center gap-1 px-2 py-1 rounded border border-light-outline-variant bg-light-surface-container-lowest text-light-primary font-label text-label-sm font-bold hover:bg-success-container"
                      @click="toggleRepoEdit(idx)"
                    >
                      <span class="material-symbols-outlined text-body-sm" aria-hidden="true">edit</span>
                      <span>Edit</span>
                    </button>
                    <button
                      type="button"
                      class="inline-flex items-center gap-1 px-2 py-1 rounded border border-light-outline-variant bg-light-surface-container-lowest text-light-error font-label text-label-sm font-bold hover:bg-light-error-container"
                      @click="removeRepo(idx)"
                    >
                      <span class="material-symbols-outlined text-body-sm" aria-hidden="true"
                        >delete</span
                      >
                      <span>Remove</span>
                    </button>
                  </div>
                </div>
              </div>
            </div>
          </div>

          <div
            v-if="errorMessage"
            role="alert"
            data-testid="form-error"
            class="px-gutter-md py-gutter-sm rounded bg-light-error-container text-light-on-error-container font-body text-body-sm font-semibold"
          >
            {{ errorMessage }}
          </div>

          <div
            v-if="feedbackMessage"
            role="status"
            data-testid="form-feedback"
            class="px-gutter-md py-gutter-sm rounded bg-success-container text-on-success-container font-body text-body-sm font-semibold flex items-center justify-between gap-gutter-md"
          >
            <span>{{ feedbackMessage }}</span>
            <RouterLink to="/teams" class="underline font-bold">View in Teams →</RouterLink>
          </div>

          <footer
            class="pt-gutter-md border-t border-light-outline-variant flex items-center justify-end gap-gutter-sm"
          >
            <RouterLink
              to="/teams"
              class="px-gutter-md py-gutter-sm rounded border border-light-outline-variant bg-light-surface-container-lowest text-light-on-surface font-label text-label-lg hover:bg-light-surface-container transition-colors"
            >
              Cancel
            </RouterLink>
            <button
              type="submit"
              data-testid="tf-submit-btn"
              :disabled="
                loadingTeam ||
                submitting ||
                (mode === 'update' && store.dataMode === 'api' && loadedId !== selectedTeamId)
              "
              class="inline-flex items-center gap-gutter-xs px-gutter-lg py-gutter-sm rounded bg-light-primary text-light-on-primary font-label text-label-lg font-bold shadow-sm hover:bg-light-primary-container transition-colors"
            >
              <span class="material-symbols-outlined text-title-md" aria-hidden="true"
                >check_circle</span
              >
              <span>{{ mode === 'update' ? 'Update Team' : 'Register Team' }}</span>
            </button>
          </footer>
        </form>
      </div>
    </section>
  </AppShell>
</template>
