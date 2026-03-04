<template>
  <div class="box">
    <div class="is-flex is-justify-content-space-between is-align-items-center mb-2">
      <strong>{{ $t('dashboard.thermals.title') }}</strong>
      <span class="tag" :class="canRun ? 'is-success is-light' : 'is-warning is-light'">
        {{ canRun ? $t('dashboard.thermals.ok') : $t('dashboard.thermals.gated') }}
      </span>
    </div>

    <div class="is-size-7 has-text-grey mb-3">
      <span class="mr-2">
        {{ $t('dashboard.thermals.power') }}:
        <span v-if="power?.onAc">{{ $t('dashboard.thermals.ac') }}</span>
        <span v-else>{{ $t('dashboard.thermals.battery_pct', { pct: power?.batteryPct ?? 0 }) }}</span>
      </span>
      <span>
        {{ $t('dashboard.thermals.max_temp') }}: <code>{{ formatTemp(config.maxTempC) }}</code>
      </span>
    </div>

    <table class="table is-striped is-fullwidth is-narrow">
      <thead>
        <tr>
          <th>{{ $t('dashboard.thermals.device') }}</th>
          <th class="has-text-right">{{ $t('dashboard.thermals.temp') }}</th>
          <th>{{ $t('dashboard.thermals.flags') }}</th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="[id, s] in thermalsEntries" :key="id">
          <td><code>{{ id }}</code></td>
          <td class="has-text-right">
            <span :class="tempClass(s.tempC)">
              {{ formatTemp(s.tempC) }}</span>
          </td>
          <td>
            <span v-if="s.flags?.length" class="tag is-warning is-light">
              {{ s.flags.length }}
            </span>
            <span v-else class="has-text-grey">{{ $t('common.na') }}</span>
          </td>
        </tr>
        <tr v-if="thermalsEntries.length === 0">
          <td colspan="3" class="has-text-centered has-text-grey">
            {{ $t('dashboard.thermals.none') }}
          </td>
        </tr>
      </tbody>
    </table>

    <div v-if="!canRun" class="notification is-warning is-light is-size-7">
      <ul style="margin-left: 1em;">
        <li v-for="r in reasons" :key="r">{{ $t(r) }}</li>
      </ul>
    </div>
  </div>
</template>

<script setup lang="ts">


import { computed, onMounted, onUnmounted } from 'vue';
import { useI18n } from 'vue-i18n';
import { useDevicesStore } from '@/stores/devices';
import { useThermalPowerGuard } from '@/composables/useThermalPowerGuard';

const devices = useDevicesStore();
const { t } = useI18n();

onMounted(() => { void devices.watchThermals(); });
onUnmounted(() => { devices.stopWatch?.(); });

const { canRun, reasons, thermals, power, config } = useThermalPowerGuard();
const thermalsEntries = computed(() => Array.from(thermals.entries()));

void devices.watchThermals();
function tempClass(t?: number) {
  if (typeof t !== 'number') return '';
  if (t >= config.maxTempC) return 'has-text-danger';
  if (t >= config.maxTempC - 5) return 'has-text-warning';
  return 'has-text-success';
}
function formatTemp(v?: number | null) {
  if (typeof v !== 'number') return t('common.na');
  return t('common.deg_c', { value: v.toFixed(0) });
}
</script>

