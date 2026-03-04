<template>
  <section>
    <h3 class="title is-5">{{ $t('wizard.verify.title') }}</h3>
    <p class="subtitle is-6 has-text-grey">{{ $t('wizard.verify.subtitle') }}</p>

    <div class="box">
      <div class="field is-grouped is-grouped-multiline">
        <div class="control">
          <div class="buttons are-small">
            <button class="button" :class="{ 'is-link is-light': mode === 'SAMPLE' }" @click="mode='SAMPLE'">
              {{ $t('wizard.verify.sample') }}
            </button>
            <button class="button" :class="{ 'is-link is-light': mode === 'FULL' }" @click="mode='FULL'">
              {{ $t('wizard.verify.full') }}
            </button>
          </div>
        </div>
        <div class="control" v-if="mode==='SAMPLE'">
          <input class="input is-small" type="number" v-model.number="count" min="1" :placeholder="$t('wizard.verify.count_ph')">
        </div>
        <div class="control" v-if="mode==='SAMPLE'">
          <input class="input is-small" type="number" v-model.number="sampleLen" min="1" :placeholder="$t('wizard.verify.sample_len_ph')">
        </div>
      </div>

      <div class="is-flex is-justify-content-space-between">
        <button class="button" @click="$emit('back')">
          {{ $t('common.back') }}
        </button>
        <button class="button is-primary" :disabled="busy" @click="runVerify">
          {{ $t('wizard.verify.run') }}
        </button>
      </div>
    </div>

    <div class="box">
      <h4 class="title is-6">{{ $t('wizard.verify.result') }}</h4>
      <div v-if="result">
        <article class="message" :class="result.ok ? 'is-success' : 'is-danger'">
          <div class="message-body">
            <code>{{ safeJson(result) }}</code>
          </div>
        </article>
        <div class="is-flex is-justify-content-flex-end">
          <button class="button is-link" @click="issueCert" :disabled="!result.ok">
            {{ $t('wizard.verify.issue_cert') }}
          </button>
        </div>
      </div>
      <div v-else class="has-text-grey has-text-centered is-size-7">
        {{ $t('wizard.verify.no_result') }}
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">


import { ref } from 'vue';
import { useJobsStore } from '@/stores/jobs';
import { useReportsStore } from '@/stores/reports';
import { useToasts } from '@/composables/useToasts';

const props = defineProps<{ planId: string; runId?: string }>();
defineEmits<{ (e: 'back'): void }>();

const jobs = useJobsStore();
const reports = useReportsStore();
const toasts = useToasts();

const mode = ref<'SAMPLE' | 'FULL'>('SAMPLE');
const count = ref(64);
const sampleLen = ref(4096);
const busy = ref(false);
const result = ref<{ ok: boolean; details?: unknown } | null>(null);

function safeJson(v: unknown) {
  try { return JSON.stringify(v, null, 2); } catch { return '{}'; }
}

async function runVerify() {
  if (!jobs.activePlan) {
    toasts.warning('errors.wizard.missing_plan');
    return;
  }
  busy.value = true;
  try {
    if (mode.value === 'FULL') {
      result.value = await jobs.verify({ kind: 'FULL' }, undefined) as any;
    } else {
      result.value = await jobs.verify({ kind: 'SAMPLE', count: count.value, sampleLen: sampleLen.value }, undefined) as any;
    }
    if (result.value?.ok) {
      await issueCert();
    }
  } catch {
  } finally {
    busy.value = false;
  }
}

async function issueCert() {
  if (!result.value?.ok) {
    toasts.warning('wizard.verify.issue_cert_block');
    return;
  }
  try {
    const path = await reports.issueCertificate(props.planId, props.runId ?? 'run-latest', '');
    toasts.success('toast.reports.certificate_ok', { path });
  } catch {
    
  }
}
</script>

