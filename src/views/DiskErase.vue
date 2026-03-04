<template>
  <section class="section page-disk-erase">
    <div class="container">
      <Toolbar>
        <template #left>
          <h2 class="title is-4">{{ $t('disk_erase.title') }}</h2>
        </template>
      </Toolbar>

      <div v-if="step==='select'" class="columns">
        <div class="column is-10 is-offset-1">
          <div class="box devices-card">
            <div class="is-flex is-justify-content-space-between is-align-items-center mb-2">
              <strong>{{ $t('wizard.scan.devices') }}</strong>
              <button class="button is-small" @click="refresh">{{ $t('common.refresh') }}</button>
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
                  <td colspan="4" class="has-text-grey has-text-centered">{{ $t('wizard.scan.none') }}</td>
                </tr>
              </tbody>
            </table>
          </div>
          <div class="is-flex is-justify-content-flex-end mt-3">
            <button class="button is-primary" :disabled="selected.size===0" @click="toPlan">{{ $t('common.next') }}</button>
          </div>
        </div>
      </div>

      <div v-else-if="step==='plan'">
        <PlanPanel :targets="targets" @back="step='select'" @next="onPlanNext" />
      </div>
      <div v-else-if="step==='run'">
        <RunPanel :plan-id="planId" @back="step='plan'" @next="step='verify'" />
      </div>
      <div v-else-if="step==='verify'">
        <VerifyPanel :plan-id="planId" :run-id="runId" @back="step='run'" />
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">
import { ref, onMounted } from 'vue';
import Toolbar from '@/components/common/Toolbar.vue';
import PlanPanel from '@/components/wizard/PlanPanel.vue';
import RunPanel from '@/components/wizard/RunPanel.vue';
import VerifyPanel from '@/components/wizard/VerifyPanel.vue';
import type { EraseTarget } from '@/services/ipc/types';
import { useDevicesStore } from '@/stores/devices';
import '@/styles/DiskErase.scss';

const devices = useDevicesStore();

type Step = 'select'|'plan'|'run'|'verify';
const step = ref<Step>('select');
const selected = ref(new Set<string>());
const targets = ref<EraseTarget[]>([]);
const planId = ref<string>('');
const runId = ref<string>('run-latest');

onMounted(async () => { await refresh(); });

async function refresh() {
  try { await devices.refresh(); } catch {}
}

function toggle(id: string) {
  if (selected.value.has(id)) selected.value.delete(id);
  else selected.value.add(id);
}

function prettyBytes(n?: number | null) {
  const v = typeof n === 'number' ? n : 0;
  const u = ['B','KB','MB','GB','TB']; let i = 0; let x = v;
  while (x >= 1024 && i < u.length - 1) { x /= 1024; i++; }
  return `${x.toFixed(1)} ${u[i]}`;
}

function toPlan() {
  const out: EraseTarget[] = [];
  for (const id of selected.value) {
    const d = devices.list.find(x => x.id === id);
    if (d) out.push({ kind: 'DEVICE', path: d.id, len: d.size_bytes ?? undefined });
  }
  targets.value = out;
  step.value = 'plan';
}

function onPlanNext(id: string) {
  planId.value = id;
  step.value = 'run';
}
</script>

<style scoped>

</style>

