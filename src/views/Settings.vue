<template>
  <section class="section page-settings">
    <div class="container">
      <Toolbar>
        <template #left><h2 class="title is-4">{{ $t('settings.title') }}</h2></template>
        <template #right>
          <button class="button is-small" @click="reload">{{ $t('common.reload') }}</button>
          <button class="button is-primary is-small" @click="save">{{ $t('common.save') }}</button>
        </template>
      </Toolbar>

      <div class="columns">
        <!-- UI -->
        <div class="column is-4">
          <div class="box settings-card">
            <h4 class="title is-6">{{ $t('settings.ui.title') }}</h4>
            <div class="field">
              <label class="label is-small">{{ $t('settings.ui.language') }}</label>
              <div class="select is-small is-fullwidth">
                <select v-model="locale">
                  <option v-for="l in locales" :key="l" :value="l">{{ l.toUpperCase() }}</option>
                </select>
              </div>
            </div>
            <div class="field">
              <label class="label is-small">{{ $t('settings.ui.theme') }}</label>
              <ThemeToggle />
            </div>
            <div class="field">
              <label class="checkbox">
                <input type="checkbox" v-model="ui.compact" />
                <span class="is-size-7">{{ $t('settings.ui.compact') }}</span>
              </label>
            </div>
          </div>
        </div>

        <!-- Safety -->
        <div class="column is-4">
          <div class="box settings-card">
            <h4 class="title is-6">{{ $t('settings.safety.title') }}</h4>
            <div class="field">
              <label class="checkbox">
                <input type="checkbox" v-model="safety.requireHoldToConfirm" />
                <span class="is-size-7">{{ $t('settings.safety.hold_confirm') }}</span>
              </label>
            </div>
            <div class="field">
              <label class="label is-small">{{ $t('settings.safety.safe_paths') }}</label>
              <textarea class="textarea is-small" v-model="safePathsRaw" rows="5" :placeholder="$t('settings.safety.safe_paths_ph')"></textarea>
              <p class="help is-size-7">{{ $t('settings.safety.safe_paths_help') }}</p>
            </div>
          </div>
        </div>

        <!-- Profiles -->
        <div class="column is-4">
          <div class="box settings-card">
            <h4 class="title is-6">{{ $t('settings.profiles.title') }}</h4>
            <table class="table is-narrow is-fullwidth">
              <thead>
                <tr>
                  <th>{{ $t('settings.profiles.id') }}</th>
                  <th>{{ $t('settings.profiles.label') }}</th>
                  <th>{{ $t('settings.profiles.engine') }}</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="p in settings.profiles" :key="p.id">
                  <td><code>{{ p.id }}</code></td>
                  <td>{{ p.label }}</td>
                  <td><code>{{ p.engine_profile }}</code></td>
                </tr>
                <tr v-if="settings.profiles.length===0">
                  <td colspan="3" class="has-text-centered has-text-grey">{{ $t('settings.profiles.none') }}</td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>
      </div>

      <!-- Tools -->
      <div class="columns">
        <div class="column is-6">
          <div class="box settings-card">
            <h4 class="title is-6">{{ $t('settings.tools.title') }}</h4>
            <div class="field">
              <label class="label is-small">{{ $t('settings.tools.smartctl') }}</label>
              <div class="is-size-7 mb-2">
                <span :class="['tag', smartctlFound ? 'is-success is-light' : 'is-warning is-light']">
                  {{ smartctlFound ? $t('settings.tools.detected') : $t('settings.tools.not_detected') }}
                </span>
                <span v-if="smartctlPath" class="ml-2"><code>{{ smartctlPath }}</code></span>
              </div>
              <div class="field has-addons">
                <p class="control is-expanded">
                  <input class="input is-small" v-model="smartctlPathInput" :placeholder="$t('settings.tools.path_ph')" />
                </p>
                <p class="control">
                  <button class="button is-small" @click="detectSmartctl">{{ $t('settings.tools.detect') }}</button>
                </p>
                <p class="control">
                  <button class="button is-primary is-small" @click="saveSmartctl">{{ $t('settings.tools.use') }}</button>
                </p>
              </div>
              <p class="help is-size-7">{{ $t('settings.tools.help') }}</p>
            </div>
          </div>
        </div>
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">


import Toolbar from '@/components/common/Toolbar.vue';
import { computed, onMounted, ref, watch } from 'vue';
import ThemeToggle from '@/components/common/ThemeToggle.vue';
import '@/styles/Settings.scss';
import { i18n, setLocale } from '@/i18n';
import { useSettingsStore } from '@/stores/settings';
import { useToasts } from '@/composables/useToasts';
import { useIpc } from '@/composables/useIpc';

const settings = useSettingsStore();
const toasts = useToasts();
const { call } = useIpc();

const ui = settings.ui;
const safety = settings.safety;
const safePathsRaw = ref('');
const locales = i18n.global.availableLocales;
const locale = ref<string>(i18n.global.locale.value as string);

onMounted(async () => {
  try {
    await settings.loadDefaults();
    safePathsRaw.value = settings.safety.safeListPaths.join('\n');
    await detectSmartctl();
  } catch {}
});

watch(locale, (l) => setLocale(l));

const safePaths = computed({
  get: () => safePathsRaw.value.split(/\r?\n/).map(s => s.trim()).filter(Boolean),
  set: (arr: string[]) => { safePathsRaw.value = arr.join('\n'); },
});

async function reload() {
  try {
    await settings.loadDefaults();
    safePathsRaw.value = settings.safety.safeListPaths.join('\n');
  } catch {}
}

async function save() {
  settings.safety.safeListPaths = safePaths.value;
  try {
    await settings.save();
    toasts.success('toast.settings.save_ok');
  } catch {}
}

const smartctlFound = ref(false);
const smartctlPath = ref<string | undefined>(undefined);
const smartctlPathInput = ref('');

async function detectSmartctl() {
  try {
    const res = await call('smartctl_status' as any, {});
    smartctlFound.value = !!res?.found;
    smartctlPath.value = res?.path;
    if (res?.path) smartctlPathInput.value = res.path;
  } catch {}
}

async function saveSmartctl() {
  const p = smartctlPathInput.value.trim();
  if (!p) return;
  try {
    await call('smartctl_set_path' as any, { path: p });
    await detectSmartctl();
    toasts.success('toast.settings.save_ok');
  } catch {}
}
</script>

