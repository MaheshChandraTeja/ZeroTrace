

import { defineStore } from 'pinia';
import { computed, reactive, ref, onScopeDispose, getCurrentScope } from 'vue';
import type { Device, ThermalSample, PowerSample } from '@/services/ipc/types';
import { useIpc } from '@/composables/useIpc';
import { useToasts } from '@/composables/useToasts';

export const useDevicesStore = defineStore('devices', () => {
  const { call, on, EVENTS } = useIpc();
  const toasts = useToasts();

  const list = ref<Device[]>([]);
  const selectedIds = ref<string[]>([]);
  const lastRefreshedAt = ref<number>(0);

  const thermals = reactive(new Map<string, ThermalSample>());
  const power = ref<PowerSample | null>(null);
  const smartctl = ref<{ found: boolean; path?: string }>({ found: false });

  let unsubs: Array<() => void> = [];
  let watching = false;

  const byId = (id: string) => computed(() => list.value.find(d => d.id === id) || null);
  const selected = computed(() => list.value.filter(d => selectedIds.value.includes(d.id)));
  const ssds = computed(() => list.value.filter(d => d.kind === 'SSD' || d.kind === 'NVMe'));
  const hdds = computed(() => list.value.filter(d => d.kind === 'HDD'));

  function toUiDevice(raw: any): Device {
    const id = raw?.id || raw?.path || raw?.name || String(raw?.device || raw?.dev || 'unknown');
    const bus = String(raw?.bus || '').toUpperCase();
    const interfaceMap: Record<string, Device['interface']> = {
      NVME: 'NVMe', ATA: 'SATA', SATA: 'SATA', SCSI: 'SAS', SAS: 'SAS', USB: 'USB', UNKNOWN: 'Unknown', '': 'Unknown', undefined: 'Unknown' as any,
    };
    const iface = interfaceMap[bus as keyof typeof interfaceMap] ?? 'Unknown';
    const healthOverall = raw?.health?.overall ? String(raw.health.overall).toUpperCase() : undefined;
    const health: Device['health'] = healthOverall?.includes('FAIL') ? 'FAIL' : healthOverall?.includes('WARN') ? 'WARN' : healthOverall?.includes('OK') || healthOverall?.includes('PASS') ? 'OK' : undefined;
    const temp = typeof raw?.temp_c === 'number' ? raw.temp_c : typeof raw?.tempC === 'number' ? raw.tempC : typeof raw?.health?.temp_c === 'number' ? raw.health.temp_c : null;
    const kind: Device['kind'] = iface === 'NVMe' ? 'NVMe' : 'Unknown';
    const sizeBytes = typeof raw?.size_bytes === 'number' ? raw.size_bytes : typeof raw?.sizeBytes === 'number' ? raw.sizeBytes : typeof raw?.size === 'number' ? raw.size : undefined;
    return {
      id,
      model: raw?.model ?? undefined,
      serial: raw?.serial ?? undefined,
      size_bytes: sizeBytes,
      kind,
      interface: iface,
      temp_c: temp,
      health: health ?? 'Unknown',
    } as Device;
  }

  async function refresh(): Promise<void> {
    console.debug('[devices.refresh.req]');
    try {
      const res = await call('devices_list', {} as any);
      list.value = Array.isArray(res) ? res.map(toUiDevice) : [];
      lastRefreshedAt.value = Date.now();
      console.debug('[devices.refresh.ok]', { count: res.length });
      toasts.success('toast.devices.refreshed', { count: res.length });
    } catch (e) {
      console.error('[devices.refresh.err]', e);
      toasts.error('errors.devices.refresh_failed');
      throw e;
    }
  }

  async function watchThermals(): Promise<void> {
    if (watching) return;
    watching = true;
    console.debug('[devices.thermals.watch.start]');

    unsubs.push(await on('EVENT_THERMALS', (p: ThermalSample | ThermalSample[]) => {
      const list = Array.isArray(p) ? p : [p];
      for (const s of list) {
        if (!s?.deviceId) continue;
        thermals.set(s.deviceId, { ...s, ts: Date.now() });
      }
    }));

    unsubs.push(await on('EVENT_POWER', (p: PowerSample) => {
      power.value = { ...p, ts: Date.now() };
    }));
  }

  async function checkSmartctl(): Promise<void> {
    try {
      const res = await call('smartctl_status' as any, {});
      smartctl.value = { found: !!res?.found, path: res?.path } as any;
    } catch (e) {  }
  }

  function select(id: string) {
    if (!selectedIds.value.includes(id)) selectedIds.value.push(id);
  }
  function deselect(id: string) {
    selectedIds.value = selectedIds.value.filter(x => x !== id);
  }
  function selectMany(ids: string[]) {
    const set = new Set(selectedIds.value);
    for (const id of ids) set.add(id);
    selectedIds.value = Array.from(set);
  }

  function stopWatch() {
    unsubs.forEach(u => u());
    unsubs = [];
    watching = false;
    console.debug('[devices.thermals.watch.stop]');
  }
  if (getCurrentScope()) onScopeDispose(stopWatch);

  return {
    list, selectedIds, lastRefreshedAt, thermals, power, smartctl,
    byId, selected, ssds, hdds,
    refresh, watchThermals, select, deselect, selectMany, stopWatch, checkSmartctl,
  };
});

