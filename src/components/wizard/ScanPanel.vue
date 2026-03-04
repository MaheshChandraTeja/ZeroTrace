<template>
  <section>
    <h3 class="title is-5">{{ $t('wizard.scan.title') }}</h3>
    <p class="subtitle is-6 has-text-grey">{{ $t('wizard.scan.subtitle') }}</p>

    <div class="columns">
      <div class="column is-half">
        <!-- Devices table -->
        <div class="box">
          <div class="is-flex is-justify-content-space-between is-align-items-center mb-2">
            <strong>{{ $t('wizard.scan.devices') }}</strong>
            <button class="button is-small" @click="refresh">
              {{ $t('common.refresh') }}
            </button>
          </div>
          <table class="table is-striped is-fullwidth is-hoverable is-narrow">
            <thead>
              <tr>
                <th>{{ $t('wizard.scan.model') }}</th>
                <th>{{ $t('wizard.scan.size') }}</th>
                <th>{{ $t('wizard.scan.kind') }}</th>
                <th class="has-text-right">{{ $t('wizard.scan.select') }}</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="d in devices.list" :key="d.id">
                <td><code>{{ d.model ?? d.id }}</code></td>
                <td>{{ prettyBytes(d.size_bytes) }}</td>
                <td>{{ d.kind }}</td>
                <td class="has-text-right">
                  <label class="checkbox">
                    <input type="checkbox" :checked="selected.has(d.id)" @change="toggle(d.id)" />
                  </label>
                </td>
              </tr>
              <tr v-if="devices.list.length === 0">
                <td colspan="4" class="has-text-grey has-text-centered">
                  {{ $t('wizard.scan.none') }}
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <div class="column is-half">
        <!-- File/Folder drop -->
        <div
          class="box has-text-centered"
          :class="{ 'has-background-light': hovering }"
          ref="dropZone"
        >
          <div class="mb-2">
            <span class="icon"><i class="mdi mdi-folder-plus-outline" /></span>
          </div>
          <div class="is-size-6">
            {{ $t('wizard.scan.drop_hint') }}
          </div>
          <div v-if="dropped.length" class="mt-3">
            <ul class="is-size-7">
              <li v-for="p in dropped" :key="p"><code>{{ p }}</code></li>
            </ul>
          </div>
        </div>

        <div class="is-flex is-justify-content-space-between mt-3">
          <button class="button" @click="$emit('back')">
            {{ $t('common.back') }}
          </button>
          <button class="button is-primary" :disabled="!canContinue" @click="proceed">
            {{ $t('common.next') }}
          </button>
        </div>
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">


import { onMounted, ref, computed } from 'vue';
import type { EraseTarget } from '@/services/ipc/types';
import { useDevicesStore } from '@/stores/devices';
import { useDragDrop } from '@/composables/useDragDrop';
import { useToasts } from '@/composables/useToasts';
import { useIpc } from '@/composables/useIpc';

const emit = defineEmits<{
  (e: 'next', targets: EraseTarget[]): void;
  (e: 'back'): void;
}>();

const devices = useDevicesStore();
const toasts = useToasts();
const { call } = useIpc();

const selected = ref(new Set<string>());
const dropped = ref<string[]>([]);

function toggle(id: string) {
  if (selected.value.has(id)) selected.value.delete(id);
  else selected.value.add(id);
}

async function refresh() {
  try {
    await devices.refresh();
  } catch (e) {
  }
}

function prettyBytes(n?: number | null) {
  const v = typeof n === 'number' ? n : 0;
  const u = ['B','KB','MB','GB','TB']; let i = 0; let x = v;
  while (x >= 1024 && i < u.length - 1) { x /= 1024; i++; }
  return `${x.toFixed(1)} ${u[i]}`;
}


const dropZone = ref<HTMLElement | null>(null);
const { hovering, bindFallback } = useDragDrop(
  {
    safeList: [],
    confirm: async (key, meta) => {
      console.debug('[wizard.scan.confirm]', { key, meta });
      return true;
    },
    confirmKey: 'wizard.scan.confirm_add_paths',
    maxItems: 128,
  },
  ({ paths }) => {
    dropped.value = Array.from(new Set([...dropped.value, ...paths]));
  },
);

onMounted(() => {
  if (dropZone.value) bindFallback(dropZone.value);
});



const canContinue = computed(() => selected.value.size > 0 || dropped.value.length > 0);

async function proceed() {
  const targets: EraseTarget[] = [];
  for (const id of selected.value) {
    const d = devices.list.find(x => x.id === id);
    if (d) targets.push({ kind: 'DEVICE', path: d.id, len: d.size_bytes ?? undefined });
  }
  if (dropped.value.length) {
    try {
      const scanned = await call('scan_path', { paths: dropped.value });
      targets.push(...scanned);
    } catch (e) {
      console.error('[wizard.scan.paths.err]', e);
      toasts.error('errors.wizard.scan_paths_failed');
      return;
    }
  }

  if (targets.length === 0) {
    toasts.warning('wizard.scan.no_targets_selected');
    return;
  }
  console.debug('[wizard.scan.next]', { count: targets.length });
  emit('next', targets);
}
</script>

