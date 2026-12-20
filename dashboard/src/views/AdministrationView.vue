<script setup lang="ts">
import { ref, reactive, onUnmounted } from 'vue';
import AppShell from '@/components/AppShell.vue';
import QueryState from '@/components/QueryState.vue';
import LiveChecks from '@/components/LiveChecks.vue';
import { useAccess } from '@/features/access';
import { useCommand } from '@/features/command';
import { useResource } from '@/api/queries';
import { useTelemetryStore } from '@/stores/telemetry';
import type { SessionRecord } from '@/types/telemetry';

import { diagnostics } from '@/features/diagnostics';
interface Key {
  id: string;
  name: string;
  keyPrefix: string;
  isActive: boolean;
  expiresAt?: string;
  lastUsedAt?: string;
  scopes: string[];
}
interface Event {
  actorEmail: string;
  createdAt: string;
  action: string;
  resourceType: string;
  resourceId: string;
  requestId: string;
  id: number;
}
const store = useTelemetryStore(),
  { admin, audit } = useAccess();
const realtimeUrl = window.__ECOSCAN_ENV__?.VITE_NEON_REALTIME_URL;
const { pending, execute, message, error } = useCommand();
const account = reactive({ action: 'invite', email: '', role: 'developer' });
const grant = ref('');
async function manage() {
  grant.value = '';
  if (!confirm('Confirm ' + account.action + ' for ' + account.email + '?')) return;
  const result = await execute<{ code?: string }>('manageAccount', {}, { ...account }, () => ({}), [
    'listAuditEvents'
  ]);
  grant.value = result?.code || '';
}
const demoKeys = ref<Key[]>([]);
const sessions = useResource<{ items: SessionRecord[] }>(
  () => 'listSessions',
  () => ({}),
  () => ({
    items: [
      {
        sessionId: 'demo',
        userAgent: 'Demo browser',
        ipAddress: 'Local',
        current: true,
        lastSeenAt: 'Now',
        createdAt: 'Today',
        expiresAt: 'On exit'
      }
    ]
  })
);
const keys = useResource<{ items: Key[] }>(
  () => 'listApiKeys',
  () => ({}),
  () => ({ items: demoKeys.value }),
  () => admin.value
);
const offset = ref(0);
const events = useResource<{ items: Event[]; nextCursor?: string }>(
  () => 'listAuditEvents',
  () => ({ limit: 25, offset: offset.value }),
  () => ({ items: [] }),
  () => audit.value
);
const draft = reactive({ name: '', team: '', repository: '', expiresInDays: 90 });
const secret = ref('');
onUnmounted(() => (secret.value = ''));
async function revoke(sessionId: string) {
  if (confirm('End this session?'))
    await execute('revokeSession', { sessionId }, undefined, () => true, ['listSessions']);
}
async function keyAction(action: 'rotateKey' | 'createApiKey' | 'revokeKey', id?: string) {
  if (
    id &&
    !confirm(
      action === 'rotateKey'
        ? 'Rotate this key? The old value will stop working.'
        : 'Revoke this key?'
    )
  )
    return;
  secret.value = '';
  const body = id
    ? undefined
    : { ...draft, team: draft.team || undefined, repository: draft.repository || undefined };
  const result = await execute<{ apiKey?: string }>(
    action,
    { keyId: id },
    body,
    () => {
      const existing = demoKeys.value.find((k) => k.id === id);
      if (action === 'revokeKey') {
        if (existing) existing.isActive = false;
        return {};
      }
      const keyPrefix = 'demo-' + crypto.randomUUID().slice(0, 8);
      if (existing) existing.keyPrefix = keyPrefix;
      else
        demoKeys.value.push({
          id: crypto.randomUUID(),
          keyPrefix,
          isActive: true,
          name: draft.name,
          scopes: ['scans:write', draft.team, draft.repository].filter(Boolean)
        });
      return { apiKey: keyPrefix + '-demo-only' };
    },
    ['listApiKeys', 'listAuditEvents']
  );
  secret.value = result?.apiKey || '';
  if (result && action === 'createApiKey') draft.name = '';
}
</script>
<template>
  <AppShell>
    <div class="toolbar">
      <h1>Administration</h1>
      {{ store.userSession.organization }} · {{ store.userSession.role }}
    </div>
    <p role="status">{{ message }}</p>
    <p v-if="error" role="alert">{{ error }}</p>
    <LiveChecks
      v-if="admin && store.dataMode === 'api' && store.userSession.authenticated && store.userSession.sessionId && realtimeUrl"
      :key="store.userSession.sessionId"
      :session-id="store.userSession.sessionId"
      :url="realtimeUrl"
    />
    <section class="panel">
      <h2>Active sessions</h2>
      <QueryState
        :error="sessions.error.value"
        :busy="sessions.busy.value"
        :empty="!sessions.data.value?.items.length"
        @retry="sessions.retry()"
      />
      <article class="toolbar" v-for="s in sessions.data.value?.items" :key="s.sessionId">
        <strong>{{ s.userAgent || 'Unknown browser' }}</strong>{{ s.lastSeenAt }} · Expires
        {{ s.expiresAt }} <span v-if="s.current" class="status">Current session</span
        ><button v-else :disabled="pending" @click="revoke(s.sessionId)">Revoke session</button>
      </article>
    </section>
    <form
      v-if="admin && store.dataMode === 'api'"
      class="panel no-print"
      @submit.prevent="manage"
      @input="grant = ''"
    >
      <h2>Account access</h2>
      <p>
        Verify the recipient before sharing a code privately. Administrator accounts require
        operator assistance.
      </p>
      <fieldset :disabled="pending" class="toolbar">
        <label
          >Work email<input v-model.trim="account.email" type="email" autocomplete="off" required
        /></label>
        <label
          >Action<select v-model="account.action">
            <option value="invite">Invite for 24 hours</option>
            <option value="recover">Issue 15-minute recovery code</option>
            <option value="revoke">Revoke pending codes</option>
            <option value="role">Change role and revoke sessions</option>
          </select></label
        >
        <label v-if="['invite', 'role'].includes(account.action)"
          >Role<select v-model="account.role">
            <option
              v-for="r in [
                'developer',
                'viewer',
                'team_lead',
                'sustainability_manager',
                'security_auditor'
              ]"
              :key="r"
            >
              {{ r }}
            </option>
          </select></label
        >
        <button>Apply</button>
      </fieldset>
      <p v-if="grant">
        One-time code <code>{{ grant }}</code>
        <button type="button" @click="grant = ''">Hide</button>
      </p>
    </form>
    <section class="panel no-print" v-if="admin">
      <h2>CI API keys</h2>
      <form class="toolbar" @submit.prevent="keyAction('createApiKey')">
        <label>Name<input v-model.trim="draft.name" required maxlength="120" /></label>
        <label>Team scope<input v-model.trim="draft.team" maxlength="160" /></label>
        <label>Repository scope<input v-model.trim="draft.repository" maxlength="200" /></label>
        <label
          >Days valid<input
            v-model.number="draft.expiresInDays"
            type="number"
            min="1"
            max="365"
            required
        /></label>
        <button class="action" :disabled="pending || !!secret">Create key</button>
      </form>
      <p>Empty scopes allow scan submission across the organization.</p>
      <section v-if="secret" class="panel" role="status">
        Save this secret now. It is shown once.<code>{{ secret }}</code
        ><button @click="secret = ''">Dismiss secret</button>
      </section>
      <QueryState
        :busy="keys.busy.value"
        :error="keys.error.value"
        :empty="!keys.data.value?.items.length"
        @retry="keys.retry()"
      />
      <article v-for="k in keys.data.value?.items" :key="k.id" class="toolbar">
        <strong>{{ k.name }}</strong>{{ k.keyPrefix }} · {{ k.scopes.join(', ') }} · Last used
        {{ k.lastUsedAt || 'never' }} · Expiry {{ k.expiresAt || 'none' }}
        <template v-if="k.isActive"
          ><button :disabled="pending || !!secret" @click="keyAction('rotateKey', k.id)">
            Rotate</button
          ><button :disabled="pending || !!secret" @click="keyAction('revokeKey', k.id)">
            Revoke
          </button></template
        ><span v-else>Revoked</span>
      </article>
    </section>
    <section class="panel" v-if="audit">
      <div class="toolbar">
        <h2>Audit history</h2>
        <RouterLink to="/reports?type=audit">Audit report</RouterLink>
      </div>
      <QueryState
        :busy="events.busy.value"
        :error="events.error.value"
        :empty="!events.data.value?.items.length"
        @retry="events.retry()"
      />
      <div v-for="e in events.data.value?.items" :key="e.id">
        {{ e.createdAt }} · {{ e.actorEmail }} · {{ e.action }} · {{ e.resourceType }}
        {{ e.resourceId }} · {{ e.requestId }}
      </div>
      <div class="toolbar">
        <button :disabled="offset === 0" @click="offset -= 25">Previous</button
        ><button :disabled="!events.data.value?.nextCursor" @click="offset += 25">Next</button>
      </div>
    </section>
    <details class="panel">
      <summary>Browser diagnostics</summary>
      <p>
        Local to this page session · {{ diagnostics.navigations }} navigations · last route
        {{ diagnostics.lastNavigationMs }} ms · largest paint
        {{ diagnostics.largestPaintMs || 'unavailable' }} · {{ diagnostics.errors }} browser errors
      </p>
    </details>
  </AppShell>
</template>
