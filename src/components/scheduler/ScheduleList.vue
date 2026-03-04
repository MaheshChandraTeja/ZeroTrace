<template>
  <div class="box">
    <div class="is-flex is-justify-content-space-between is-align-items-center mb-2">
      <strong>{{ $t('scheduler.list.title') }}</strong>
      <div class="buttons are-small">
        <button class="button" @click="refresh">{{ $t('common.refresh') }}</button>
        <button class="button is-primary" @click="$emit('create')">{{ $t('scheduler.list.add') }}</button>
      </div>
    </div>

    <table class="table is-fullwidth is-striped is-hoverable is-narrow">
      <thead>
        <tr>
          <th>{{ $t('scheduler.list.cron') }}</th>
          <th>{{ $t('scheduler.list.job_id') }}</th>
          <th>{{ $t('scheduler.list.created') }}</th>
          <th>{{ $t('scheduler.list.last') }}</th>
          <th class="has-text-right">{{ $t('common.actions') }}</th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="s in items" :key="s.id">
          <td><code>{{ s.cron }}</code></td>
          <td><code>{{ s.job_id }}</code></td>
          <td class="is-size-7 has-text-grey">{{ s.created_utc }}</td>
          <td class="is-size-7 has-text-grey">{{ s.last_tick_utc ?? $t('common.na') }}</td>
          <td class="has-text-right">
            <label class="checkbox mr-3">
              <input type="checkbox" :checked="s.enabled" @change="toggle(s)" />
              <span class="is-size-7">{{ $t('scheduler.list.enabled') }}</span>
            </label>
            <button class="button is-small" @click="remove(s)">{{ $t('common.remove') }}</button>
          </td>
        </tr>
        <tr v-if="items.length === 0">
          <td colspan="5" class="has-text-centered has-text-grey">
            {{ $t('scheduler.list.none') }}
          </td>
        </tr>
      </tbody>
    </table>
  </div>
</template>

<script setup lang="ts">


import { onMounted, computed } from 'vue';
import { useSchedulerStore } from '@/stores/scheduler';
import { useToasts } from '@/composables/useToasts';
import type { ScheduleItem } from '@/services/ipc/types';

const emit = defineEmits<{ (e: 'create'): void }>();
const sched = useSchedulerStore();
const toasts = useToasts();

const items = computed<ScheduleItem[]>(() => sched.items);

async function refresh() {
  try {
    await sched.fetch();
  } catch (e) {
    console.error('[ui.schedules.fetch.err]', e);
  }
}

async function toggle(s: ScheduleItem) {
  try {
    await sched.toggle(s.id, !s.enabled);
  } catch (e) {
    console.error('[ui.schedules.toggle.err]', e);
  }
}

async function remove(s: ScheduleItem) {
  try {
    await sched.remove(s.id);
  } catch (e) {
    console.error('[ui.schedules.remove.err]', e);
    toasts.error('errors.scheduler.remove_failed');
  }
}

onMounted(refresh);
</script>

