import { createPinia } from 'pinia';
import { createApp } from 'vue';
import { VueQueryPlugin } from '@tanstack/vue-query';
import { queries } from './api/queries';
import App from './App.vue';
import router from './router';
import './styles/main.css';
import './styles/workspace.css';

import { enableDiagnostics } from './features/diagnostics';
enableDiagnostics(router);
const app = createApp(App);
app.use(createPinia());
app.use(VueQueryPlugin, { queryClient: queries });
app.use(router);
app.mount('#app');
