<template>
  <section>
    <h3 class="title is-5">{{ $t('wizard.run.title') }}</h3>
    <p class="subtitle is-6 has-text-grey">{{ $t('wizard.run.subtitle') }}</p>

    <div class="box">
      <div class="is-flex is-justify-content-space-between is-align-items-center mb-2">
        <strong>{{ $t('wizard.run.safety') }}</strong>
        <span class="tag" :class="canRun ? 'is-success is-light' : 'is-warning is-light'">
          {{ canRun ? $t('wizard.run.ready') : $t('wizard.run.blocked') }}
        </span>
      </div>

      <div v-if="!canRun" class="notification is-warning is-light is-size-7">
        <ul style="margin-left: 1em;">
          <li v-for="r in reasons" :key="r">{{ $t(r) }}</li>
        </ul>
      </div>

      <div class="is-flex is-align-items-center is-justify-content-space-between">
        <div class="is-flex is-align-items-center">
          <label class="checkbox mr-2">
            <input type="checkbox" v-model="holdConfirm" />
          </label>
          <span class="is-size-7 has-text-grey">{{ $t('wizard.run.hold_to_confirm') }}</span>
        </div>
        <button
          class="button is-danger"
          :disabled="!canRun || !holdConfirm || jobs.isBusy"
          @click="start"
        >
          {{ $t('wizard.run.start') }}
        </button>
      </div>
    </div>

    <!-- Progress list -->
    <div class="box">
      <h4 class="title is-6">{{ $t('wizard.run.progress') }}</h4>
      <div v-for="p in progressList" :key="`${p.job_id}:${p.run_id}`" class="mb-3">
        <progress class="progress is-primary" :value="p.percent" max="100" />
        <div class="is-size-7 has-text-grey is-flex is-justify-content-space-between">
          <span>
            {{ $t('wizard.run.job') }} <code>{{ p.job_id }}</code>
            â€” {{ p.phase }}
          </span>
          <span>
            <code>{{ prettyBytes(p.bytes_done) }} / {{ prettyBytes(p.bytes_total) }}</code>
          </span>
        </div>
      </div>

      <div v-if="progressList.length === 0" class="has-text-grey has-text-centered is-size-7">
        {{ $t('wizard.run.no_active') }}
      </div>
    </div>

    <div class="is-flex is-justify-content-space-between mt-3">
      <button class="button" @click="$emit('back')">
        {{ $t('common.back') }}
      </button>
      <button class="button is-primary" :disabled="!finishedOk" @click="$emit('next')">
        {{ $t('common.next') }}
      </button>
    </div>
  </section>
</template>

<script setup lang="ts">


import { computed, ref } from 'vue';
import { useJobsStore } from '@/stores/jobs';
import { useThermalPowerGuard } from '@/composables/useThermalPowerGuard';
import { useSettingsStore } from '@/stores/settings';
import { useToasts } from '@/composables/useToasts';

const props = defineProps<{ planId: string }>();
const emit = defineEmits<{ (e: 'next'): void; (e: 'back'): void; (e: 'started', runId: string): void }>();

const jobs = useJobsStore();
const settings = useSettingsStore();
const toasts = useToasts();

const { canRun, reasons } = useThermalPowerGuard({
  requireAc: false,
});

const holdConfirm = ref(settings.safety.requireHoldToConfirm);

const progressList = computed(() => Array.from(jobs.progress.values()));
const finishedOk = computed(() => jobs.status === 'DONE');

function prettyBytes(n?: number) {
  const v = typeof n === 'number' ? n : 0;
  const u = ['B','KB','MB','GB','TB']; let i = 0; let x = v;
  while (x >= 1024 && i < u.length - 1) { x /= 1024; i++; }
  return `${x.toFixed(1)} ${u[i]}`;
}

async function start() {
  if (!jobs.activePlan) {
    toasts.warning('errors.wizard.missing_plan');
    return;
  }
  try {
    await jobs.subscribeProgress();
    const { runId } = await jobs.start(props.planId);
    emit('started', runId);
  } catch (e) {
  }
}
</script>

