

import { defineStore } from 'pinia';
import { ref } from 'vue';
import { useIpc } from '@/composables/useIpc';
import { useToasts } from '@/composables/useToasts';
import type { AdaptiveProfile } from '@/services/ipc/types';

export const useSettingsStore = defineStore('settings', () => {
  const { call } = useIpc();
  const toasts = useToasts();

  const profiles = ref<AdaptiveProfile[]>([]);
  const complianceTargets = ref<string[]>([]);
  const ui = ref<{ theme: 'dark'|'light'; compact: boolean }>({ theme: 'light', compact: false });
  const safety = ref<{ requireHoldToConfirm: boolean; safeListPaths: string[] }>({
    requireHoldToConfirm: true,
    safeListPaths: [],
  });

  async function loadDefaults(): Promise<void> {
    try {
      const res = await call('settings_defaults' as any, {});
      profiles.value = res?.profiles ?? [];
      complianceTargets.value = res?.complianceTargets ?? [];
      ui.value = res?.ui ?? ui.value;
      safety.value = res?.safety ?? safety.value;
      console.debug('[settings.defaults.ok]', { profiles: profiles.value.length });
    } catch (e) {
      console.error('[settings.defaults.err]', e);
      toasts.error('errors.settings.load_failed');
      throw e;
    }
  }

  async function save(): Promise<void> {
    try {
      await call('settings_save' as any, {
        profiles: profiles.value,
        complianceTargets: complianceTargets.value,
        ui: ui.value,
        safety: safety.value,
      });
      toasts.success('toast.settings.save_ok');
    } catch (e) {
      console.error('[settings.save.err]', e);
      toasts.error('errors.settings.save_failed');
      throw e;
    }
  }

  return { profiles, complianceTargets, ui, safety, loadDefaults, save };
});

