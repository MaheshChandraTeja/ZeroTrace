<script setup lang="ts">
import { useTheme, type ThemeChoice } from '@/composables/useTheme';
import { computed } from 'vue';
import { useI18n } from 'vue-i18n';

const { choice, set, isDark } = useTheme();
const { t } = useI18n();

const items = computed<{ label: string; value: ThemeChoice }[]>(() => ([
  { label: t('settings.ui.light'), value: 'light' },
  { label: t('settings.ui.auto'), value: 'system' },
  { label: t('settings.ui.dark'), value: 'dark' },
]));
</script>

<template>
  <div class="theme-toggle">
    <div class="buttons has-addons is-centered is-small">
      <button
        v-for="it in items"
        :key="it.value"
        class="button"
        :class="{'is-primary': choice===it.value, 'is-light': choice!==it.value}"
        @click="set(it.value)"
        :aria-pressed="choice===it.value"
      >
        <span v-if="it.value==='light'" class="icon"><i class="mdi mdi-white-balance-sunny"/></span>
        <span v-else-if="it.value==='dark'" class="icon"><i class="mdi mdi-weather-night"/></span>
        <span v-else class="icon"><i class="mdi mdi-theme-light-dark"/></span>
        <span class="ml-1">{{ it.label }}</span>
      </button>
    </div>
  </div>
</template>

<style scoped>
.theme-toggle { display:flex; align-items:center; }
.theme-toggle .button { transition: transform .15s ease, box-shadow .15s ease; }
.theme-toggle .button:active { transform: translateY(1px); }
</style>

