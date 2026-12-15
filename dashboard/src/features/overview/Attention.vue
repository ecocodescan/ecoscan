<script setup lang="ts">
import { ref } from 'vue';
import { useTelemetryStore } from '@/stores/telemetry';
import Targets from './Targets.vue';
const store = useTelemetryStore();
const view = ref(localStorage.getItem('eco.perspective') || 'Executive');
function save(value: string) {
  localStorage.setItem('eco.perspective', value);
}
</script>
<template>
  <section class="panel">
    <div class="toolbar">
      <h2>Needs attention</h2>
      <label
        >Perspective<select v-model="view" @change="save(view)">
          <option>Executive</option>
          <option>Manager</option>
          <option>Developer</option>
        </select></label
      >
    </div>
    <div class="tiles">
      <RouterLink to="/findings?severity=CRITICAL&status=active"
        ><strong>{{ store.overview.severity.critical }}</strong
        >Critical findings in latest scans</RouterLink
      >
      <RouterLink to="/scans?view=unscanned"
        ><strong>{{ store.coverage?.unscanned ?? 'Unavailable' }}</strong
        >Unscanned repositories</RouterLink
      >
      <RouterLink to="/repositories?gate=FAILED">Failed quality gates →</RouterLink>
      <RouterLink to="/scans?view=stale">Outdated scans →</RouterLink>
      <RouterLink
        v-if="view === 'Developer'"
        :to="{ path: '/findings', query: { assignee: store.userSession.email } }"
        >My findings →</RouterLink
      >
      <RouterLink v-if="view === 'Manager'" to="/teams?sort=issues">Teams with most issues →</RouterLink>
      <RouterLink to="/scans">Recent scan activity →</RouterLink>
    </div>
  </section>
  <Targets v-if="view === 'Executive'" />
</template>
