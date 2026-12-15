<script setup lang="ts">
import catalog from '@/data/ruleMetadata.json';
import { ref } from 'vue';
import { RouterLink, useRoute, useRouter } from 'vue-router';
import EcoScanLogo from '@/components/EcoScanLogo.vue';
import { postAuthTarget } from '@/utils/postAuthTarget';
import { useTelemetryStore } from '@/stores/telemetry';

const route = useRoute();
const router = useRouter();
const store = useTelemetryStore();

const fullName = ref('');
const email = ref('');
const organization = ref('');
const role = ref('Developer');
const invitationCode = ref('');
const password = ref('');
const showPassword = ref(false);
const submitting = ref(false);
const authError = ref('');

async function handleSubmit() {
  authError.value = '';
  submitting.value = true;
  try {
    await store.registerAccountAsync({
      fullName: fullName.value || (store.dataMode === 'mock' ? 'Marcus Chen' : ''),
      email: email.value || (store.dataMode === 'mock' ? 'marcus.chen@acme.io' : ''),
      organization: organization.value || 'acme',
      role: role.value,
      ...(invitationCode.value ? { invitationCode: invitationCode.value } : {}),
      password: password.value
    });
    await router.push(postAuthTarget(route.query.redirect));
  } catch (err) {
    authError.value = err instanceof Error ? err.message : 'Unable to register account.';
  } finally {
    submitting.value = false;
  }
}

async function handleGoogleSignUp() {
  if (store.dataMode === 'api') {
    authError.value = 'Register with work email below to provision an authenticated session.';
    return;
  }
  await store.signInAsync({ email: 'john.doe@acme.io', password: 'oauth-session' });
  await router.push(postAuthTarget(route.query.redirect));
}
</script>

<template>
  <div class="min-h-screen grid grid-cols-1 lg:grid-cols-12">
    <aside
      class="order-last lg:order-first lg:col-span-6 relative overflow-hidden bg-gradient-to-br from-light-primary to-light-primary-container text-light-on-primary p-gutter-xl flex flex-col justify-between"
    >
      <div
        class="banner-orb-1 pointer-events-none absolute -right-16 -top-16 w-72 h-72 rounded-full border-2 border-light-on-primary/35 bg-light-on-primary/10"
        aria-hidden="true"
      />
      <div
        class="banner-orb-2 pointer-events-none absolute -left-16 bottom-24 w-56 h-56 rounded-full border border-light-on-primary/30 bg-light-on-primary/10"
        aria-hidden="true"
      />
      <div
        class="banner-orb-1 pointer-events-none absolute right-20 bottom-12 w-24 h-24 rounded-full bg-light-on-primary/15"
        aria-hidden="true"
      />

      <div class="relative z-10">
        <EcoScanLogo wordmark-tone="inverse" />
      </div>

      <div class="relative z-10 my-gutter-xl flex flex-col gap-gutter-lg max-w-lg">
        <div
          class="rounded-lg overflow-hidden border border-light-on-primary/20 bg-light-surface-container-lowest/10 shadow-md"
        >
          <img
            src="/images/sustainability-hero.svg"
            alt="Sustainable cloud computing and green code architecture"
            class="w-full h-64 object-cover"
          />
        </div>
        <div class="flex flex-col gap-gutter-sm">
          <h1
            class="font-headline text-display-lg text-light-on-primary text-balance"
            data-design-text-token="display-lg"
          >
            Onboard your engineering team to sustainable software delivery.
          </h1>
          <p
            class="font-body text-body-md text-light-on-primary-container text-pretty"
            data-design-text-token="body-md"
          >
            Connect GitHub repositories, track ISO/IEC 21031 SCI across cloud regions, and enforce
            green Quality Gates on every pull request.
          </p>
        </div>

        <div
          class="grid grid-cols-3 gap-gutter-md pt-gutter-md border-t border-light-on-primary/20"
        >
          <div class="flex flex-col gap-gutter-xs">
            <span class="font-headline text-headline-lg text-light-on-primary tabular-nums">{{
              catalog.ids
            }}</span>
            <span class="font-body text-body-sm text-light-on-primary-container"
              >Distinct rule IDs</span
            >
          </div>
          <div class="flex flex-col gap-gutter-xs">
            <span class="font-headline text-headline-lg text-light-on-primary tabular-nums"
              >23</span
            >
            <span class="font-body text-body-sm text-light-on-primary-container"
              >Languages &amp; IaC</span
            >
          </div>
          <div class="flex flex-col gap-gutter-xs">
            <span class="font-headline text-headline-lg text-light-on-primary tabular-nums">7</span>
            <span class="font-body text-body-sm text-light-on-primary-container"
              >Industry Standards</span
            >
          </div>
        </div>
      </div>

      <p class="font-body text-body-sm text-light-on-primary-container">
        ISO/IEC 25010 SQALE · ISO/IEC 21031 SCI · SWDM v4 · CCF &amp; Boavizta
      </p>
    </aside>

    <main
      id="main-content"
      class="lg:col-span-6 bg-light-surface flex items-center justify-center p-gutter-xl"
    >
      <div
        class="w-full max-w-md bg-light-surface-container-lowest border border-light-outline-variant rounded-lg p-gutter-xl shadow-sm flex flex-col gap-gutter-lg"
      >
        <header class="flex flex-col gap-gutter-xs">
          <h2
            class="font-headline text-headline-lg text-light-on-surface"
            data-design-text-token="headline-lg"
          >
            Create your EcoScan account
          </h2>
          <p
            class="font-body text-body-md text-light-on-surface-variant"
            data-design-text-token="body-md"
          >
            Register as a team lead or developer to start tracking repository Eco-Scores and carbon
            savings.
          </p>
        </header>

        <button
          v-if="store.dataMode === 'mock'"
          type="button"
          class="w-full inline-flex items-center justify-center gap-gutter-sm px-gutter-md py-gutter-sm rounded border border-light-outline-variant bg-light-surface-container-lowest text-light-on-surface font-label text-label-lg hover:bg-light-surface-container-low focus-visible:outline-2 focus-visible:outline-light-primary transition-colors duration-state-change"
          @click="handleGoogleSignUp"
        >
          <svg class="w-5 h-5" viewBox="0 0 24 24" aria-hidden="true">
            <path
              fill="#4285F4"
              d="M23.745 12.27c0-.79-.07-1.54-.19-2.27H12v4.51h6.6c-.29 1.52-1.14 2.82-2.4 3.68v3.05h3.88c2.27-2.09 3.665-5.17 3.665-8.97z"
            />
            <path
              fill="#34A853"
              d="M12 24c3.24 0 5.95-1.08 7.93-2.91l-3.88-3.05c-1.08.72-2.45 1.16-4.05 1.16-3.12 0-5.77-2.11-6.72-4.96H1.29v3.14C3.26 21.3 7.31 24 12 24z"
            />
            <path
              fill="#FBBC05"
              d="M5.28 14.24c-.24-.72-.38-1.49-.38-2.24s.14-1.52.38-2.24V6.62H1.29C.47 8.24 0 10.06 0 12s.47 3.76 1.29 5.38l3.99-3.14z"
            />
            <path
              fill="#EA4335"
              d="M12 4.75c1.77 0 3.35.61 4.6 1.8l3.42-3.42C17.95 1.19 15.24 0 12 0 7.31 0 3.26 2.7 1.29 6.62l3.99 3.14c.95-2.85 3.6-4.96 6.72-4.96z"
            />
          </svg>
          <span>Sign up with Google</span>
        </button>

        <div v-if="store.dataMode === 'mock'" class="relative flex items-center justify-center">
          <div class="border-t border-light-outline-variant w-full" />
          <span
            class="bg-light-surface-container-lowest px-gutter-sm font-label text-label-sm text-light-on-surface-variant whitespace-nowrap"
          >
            or register with work email
          </span>
          <div class="border-t border-light-outline-variant w-full" />
        </div>

        <form class="flex flex-col gap-gutter-md" @submit.prevent="handleSubmit">
          <div
            v-if="authError"
            role="alert"
            data-testid="auth-error"
            class="px-gutter-md py-gutter-sm rounded bg-light-error-container text-light-on-error-container font-body text-body-sm font-semibold"
          >
            {{ authError }}
          </div>
          <div class="flex flex-col gap-gutter-xs">
            <label for="reg-name" class="font-label text-label-lg text-light-on-surface">
              Full Name
            </label>
            <input
              id="reg-name"
              v-model="fullName"
              type="text"
              required
              placeholder="e.g. Marcus Chen"
              class="w-full px-gutter-md py-gutter-sm rounded border border-light-outline-variant bg-light-surface-container-lowest text-body-md text-light-on-surface placeholder:text-light-on-surface-variant focus:border-light-primary focus:ring-1 focus:ring-light-primary"
            />
          </div>

          <div class="flex flex-col gap-gutter-xs">
            <label for="reg-email" class="font-label text-label-lg text-light-on-surface">
              Work Email
            </label>
            <input
              id="reg-email"
              v-model="email"
              type="email"
              required
              placeholder="name@company.com"
              class="w-full px-gutter-md py-gutter-sm rounded border border-light-outline-variant bg-light-surface-container-lowest text-body-md text-light-on-surface placeholder:text-light-on-surface-variant focus:border-light-primary focus:ring-1 focus:ring-light-primary"
            />
          </div>

          <div class="grid grid-cols-2 gap-gutter-md">
            <div class="flex flex-col gap-gutter-xs">
              <label for="reg-org" class="font-label text-label-lg text-light-on-surface">
                Organization
              </label>
              <input
                id="reg-org"
                v-model="organization"
                type="text"
                required
                placeholder="acme-corp"
                class="w-full px-gutter-md py-gutter-sm rounded border border-light-outline-variant bg-light-surface-container-lowest text-body-md text-light-on-surface placeholder:text-light-on-surface-variant focus:border-light-primary focus:ring-1 focus:ring-light-primary"
              />
            </div>
            <div v-if="store.dataMode === 'api'" class="flex flex-col gap-gutter-xs">
              <label for="invite-code" class="font-label text-label-lg">Invitation code</label>
              <input
                id="invite-code"
                v-model.trim="invitationCode"
                type="password"
                autocomplete="off"
                placeholder="Optional for local testing"
                class="rounded border-light-outline-variant"
              />
            </div>
            <div v-else class="flex flex-col gap-gutter-xs">
              <label for="reg-role" class="font-label text-label-lg text-light-on-surface">
                Role
              </label>
              <select
                id="reg-role"
                v-model="role"
                class="w-full px-gutter-md py-gutter-sm rounded border border-light-outline-variant bg-light-surface-container-lowest text-body-md text-light-on-surface focus:border-light-primary focus:ring-1 focus:ring-light-primary"
              >
                <option>Developer</option>
                <option>Team Lead</option>
                <option>Engineering Manager</option>
                <option>Leadership</option>
              </select>
            </div>
          </div>

          <div class="flex flex-col gap-gutter-xs">
            <label for="reg-password" class="font-label text-label-lg text-light-on-surface">
              Password
            </label>
            <div class="relative">
              <input
                id="reg-password"
                v-model="password"
                :type="showPassword ? 'text' : 'password'"
                required
                minlength="8"
                placeholder="Minimum 8 characters"
                class="w-full pl-gutter-md pr-12 py-gutter-sm rounded border border-light-outline-variant bg-light-surface-container-lowest text-body-md text-light-on-surface placeholder:text-light-on-surface-variant focus:border-light-primary focus:ring-1 focus:ring-light-primary"
              />
              <button
                type="button"
                aria-label="Toggle password visibility"
                class="absolute right-2 top-1/2 -translate-y-1/2 w-7 h-7 inline-flex items-center justify-center text-light-on-surface-variant hover:text-light-on-surface rounded"
                @click="showPassword = !showPassword"
              >
                <span class="material-symbols-outlined text-title-md" aria-hidden="true">
                  {{ showPassword ? 'visibility_off' : 'visibility' }}
                </span>
              </button>
            </div>
          </div>

          <button
            data-component-id="button-primary"
            data-component-type="button"
            data-component-variant="primary"
            type="submit"
            :disabled="submitting"
            class="w-full inline-flex items-center justify-center gap-gutter-sm px-gutter-md py-gutter-sm rounded bg-light-primary text-light-on-primary font-label text-label-lg shadow-sm hover:bg-light-primary-container focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-light-primary transition-colors duration-state-change disabled:opacity-60"
          >
            <span>{{ submitting ? 'Creating Account...' : 'Create Account' }}</span>
            <span class="material-symbols-outlined text-title-md" aria-hidden="true"
              >arrow_forward</span
            >
          </button>
        </form>

        <div class="text-center">
          <span class="font-body text-body-sm text-light-on-surface-variant">
            Already have an account?
            <RouterLink
              to="/login"
              class="font-label text-label-lg text-light-primary hover:underline ml-1"
            >
              Sign in
            </RouterLink>
          </span>
        </div>

        <footer
          class="pt-gutter-md border-t border-light-outline-variant flex flex-wrap items-center justify-between gap-gutter-xs text-body-sm text-light-on-surface-variant"
        >
          <span>© 2026 ecoscan</span>
          <div class="flex items-center gap-gutter-sm font-label text-label-sm">
            <a
              href="https://www.iso.org/standard/86612.html"
              target="_blank"
              rel="noopener noreferrer"
              class="hover:text-light-primary hover:underline"
            >
              ISO/IEC 21031 (SCI)
            </a>
            <a
              href="https://greensoftware.foundation/"
              target="_blank"
              rel="noopener noreferrer"
              class="hover:text-light-primary hover:underline"
            >
              GSF
            </a>
            <a
              href="https://github.com/green-code-initiative/creedengo"
              target="_blank"
              rel="noopener noreferrer"
              class="hover:text-light-primary hover:underline"
            >
              Creedengo Rules
            </a>
          </div>
        </footer>
      </div>
    </main>
  </div>
</template>
