<template>
  <form @submit.prevent="submit" novalidate>
    <div class="box">
      <h3 class="title is-6">{{ $t('scheduler.form.title') }}</h3>
      <p class="subtitle is-7 has-text-grey">{{ $t('scheduler.form.subtitle') }}</p>

      <div class="field">
        <label class="label is-small">{{ $t('scheduler.form.cron') }}</label>
        <div class="control">
          <input
            class="input is-small"
            type="text"
            v-model.trim="cron"
            :placeholder="$t('scheduler.form.cron_ph')"
            autocomplete="off"
            required
          />
        </div>
        <p v-if="cronErr" class="help is-danger">{{ $t(cronErr) }}</p>
      </div>

      <div class="field">
        <label class="label is-small">{{ $t('scheduler.form.job_id') }}</label>
        <div class="control">
          <input
            class="input is-small"
            type="text"
            v-model.trim="jobId"
            :placeholder="$t('scheduler.form.job_id_ph')"
            autocomplete="off"
            required
          />
        </div>
        <p v-if="jobErr" class="help is-danger">{{ $t(jobErr) }}</p>
      </div>

      <div class="field is-grouped is-align-items-center">
        <div class="control">
          <label class="checkbox">
            <input type="checkbox" v-model="enabled" />
            <span class="is-size-7">{{ $t('scheduler.form.enabled') }}</span>
          </label>
        </div>
      </div>

      <div class="is-flex is-justify-content-space-between">
        <button class="button" type="button" @click="$emit('cancel')">
          {{ $t('common.cancel') }}
        </button>
        <button class="button is-primary" type="submit" :disabled="submitting">
          {{ $t('common.save') }}
        </button>
      </div>
    </div>
  </form>
</template>

<script setup lang="ts">


import { ref } from 'vue';
import { useSchedulerStore } from '@/stores/scheduler';
import { useToasts } from '@/composables/useToasts';
import { safeParseSchedule } from '@/services/validation/schemas';

const emit = defineEmits<{ (e: 'saved'): void; (e: 'cancel'): void }>();

const sched = useSchedulerStore();
const toasts = useToasts();

const cron = ref('');
const jobId = ref('');
const enabled = ref(true);
const cronErr = ref<string | null>(null);
const jobErr = ref<string | null>(null);
const submitting = ref(false);

async function submit() {
  cronErr.value = null;
  jobErr.value = null;

  const candidate = { cron: cron.value, job_id: jobId.value, enabled: enabled.value };
  const parsed = safeParseSchedule(candidate);
  if (!parsed.ok) {
    console.warn('[ui.schedule.validate.err]', { issues: parsed.issues });
    cronErr.value = 'errors.validation.cron_invalid';
    jobErr.value = 'errors.validation.job_invalid';
    toasts.error('errors.scheduler.invalid');
    return;
  }

  submitting.value = true;
  try {
    await sched.add(candidate);
    toasts.success('toast.scheduler.add_ok');
    emit('saved');
    cron.value = '';
    jobId.value = '';
    enabled.value = true;
  } catch (e) {
    console.error('[ui.schedule.submit.err]', e);
  } finally {
    submitting.value = false;
  }
}
</script>

