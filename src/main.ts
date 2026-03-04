

import { createApp } from 'vue';
import { createPinia } from 'pinia';
import App from '@/App.vue';
import router from '@/router';
import { i18n } from '@/i18n';
import '@/assets/bulma.scss';
import '@mdi/font/css/materialdesignicons.css';

import { useToasts } from '@/composables/useToasts';
import { useIpc } from '@/composables/useIpc';

const app = createApp(App);
const pinia = createPinia();

app.use(pinia);
app.use(router);
app.use(i18n);


app.config.errorHandler = (err, instance, info) => {
  try {
    const { error } = useToasts();
    error('errors.ipc.invoke_failed');
  } catch (_) {
  }

  console.error('[ZeroTrace] Unhandled error:', err, info);

  try {
    const { logClientError } = useIpc();
    logClientError({
      message: (err as Error)?.message || String(err),
      stack: (err as Error)?.stack,
      info: String(info)
    }).catch(() => void 0);
  } catch (_) {
  }
};

(async () => {
  try {
    const { settings } = await import('./stores/settings');
    const s = settings();
    s.loadDefaults().catch(() => void 0);
  } catch (_) {
  }
})();

app.mount('#app');

