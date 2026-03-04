<template>
  <section class="section page-devices">
    <div class="container">
      <Toolbar>
        <template #left><h2 class="title is-4">{{ $t('devices.title') }}</h2></template>
        <template #right>
          <button class="button is-small" @click="refresh">{{ $t('common.refresh') }}</button>
        </template>
      </Toolbar>

      <div class="box devices-card">
        <article v-if="!devices.smartctl?.found" class="message is-warning is-small">
          <div class="message-body">
            {{ $t('devices.smartctl.missing') }}
            <router-link :to="{ name: 'settings' }" class="ml-2">{{ $t('devices.smartctl.configure') }}</router-link>
          </div>
        </article>
        <table class="table is-fullwidth is-striped is-hoverable is-narrow">
          <thead>
            <tr>
              <th>{{ $t('devices.model') }}</th>
              <th>{{ $t('devices.serial') }}</th>
              <th class="has-text-right">{{ $t('devices.size') }}</th>
              <th>{{ $t('devices.kind') }}</th>
              <th class="has-text-right">{{ $t('devices.temp') }}</th>
              <th>{{ $t('devices.health') }}</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="d in devices.list" :key="d.id">
              <td><code>{{ d.model ?? d.id }}</code></td>
              <td class="is-size-7 has-text-grey"><code>{{ d.serial ?? $t('common.na') }}</code></td>
              <td class="has-text-right">{{ prettyBytes(d.size_bytes) }}</td>
              <td>{{ d.kind }}</td>
              <td class="has-text-right">{{ formatTemp(d.temp_c) }}</td>
              <td>
                <span class="tag is-light" :class="healthClass(d.health)">{{ d.health ?? $t('common.unknown') }}</span>
              </td>
            </tr>
            <tr v-if="devices.list.length === 0">
              <td colspan="6" class="has-text-centered has-text-grey">{{ $t('devices.none') }}</td>
            </tr>
          </tbody>
        </table>
      </div>

      <div class="thermals-card box mt-4">
        <ThermalsWidget />
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">


import Toolbar from '@/components/common/Toolbar.vue';
import ThermalsWidget from '@/components/dashboard/ThermalsWidget.vue';
import { onMounted } from 'vue';
import { useI18n } from 'vue-i18n';
import { useDevicesStore } from '@/stores/devices';
import '@/styles/Devices.scss';

const devices = useDevicesStore();
const { t } = useI18n();

onMounted(async () => {
  try {
    await devices.refresh();
    await devices.watchThermals();
    await devices.checkSmartctl?.();
  } catch (e) {  }
});

function prettyBytes(n?: number | null) {
  const v = typeof n === 'number' ? n : 0;
  const u = ['B','KB','MB','GB','TB']; let i = 0; let x = v;
  while (x >= 1024 && i < u.length - 1) { x /= 1024; i++; }
  return `${x.toFixed(1)} ${u[i]}`;
}
function formatTemp(v?: number | null) {
  if (typeof v !== 'number') return t('common.na');
  return t('common.deg_c', { value: v.toFixed(0) });
}
function healthClass(h?: string | null) {
  switch (h) { case 'OK': return 'is-success'; case 'WARN': return 'is-warning'; case 'FAIL': return 'is-danger'; default: return ''; }
}
</script>

