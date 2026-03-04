

import { defineStore } from 'pinia';
import { ref } from 'vue';
import { useIpc } from '@/composables/useIpc';
import { useToasts } from '@/composables/useToasts';
import type { ScheduleItem } from '@/services/ipc/types';

export const useSchedulerStore = defineStore('scheduler', () => {
  const { call } = useIpc();
  const toasts = useToasts();

  const items = ref<ScheduleItem[]>([]);

  async function fetch(): Promise<void> {
    try {
      const res = await call('schedules_fetch' as any, {});
      items.value = res as unknown as ScheduleItem[];
      console.debug('[sched.fetch.ok]', { count: items.value.length });
    } catch (e) {
      console.error('[sched.fetch.err]', e);
      toasts.error('errors.scheduler.fetch_failed');
      throw e;
    }
  }

  async function add(item: Omit<ScheduleItem, 'id' | 'last_tick_utc'>): Promise<void> {
    try {
      const created = await call('schedules_add' as any, { item });
      items.value.push(created as ScheduleItem);
      toasts.success('toast.scheduler.add_ok');
    } catch (e) {
      console.error('[sched.add.err]', e);
      toasts.error('errors.scheduler.add_failed');
      throw e;
    }
  }

  async function toggle(id: string, enabled: boolean): Promise<void> {
    try {
      await call('schedules_toggle' as any, { id, enabled });
      const it = items.value.find(x => x.id === id);
      if (it) it.enabled = enabled;
      toasts.info('toast.scheduler.toggle_ok', { enabled });
    } catch (e) {
      console.error('[sched.toggle.err]', e);
      toasts.error('errors.scheduler.toggle_failed');
      throw e;
    }
  }

  async function remove(id: string): Promise<void> {
    try {
      await call('schedules_remove' as any, { id });
      items.value = items.value.filter(x => x.id !== id);
      toasts.success('toast.scheduler.remove_ok');
    } catch (e) {
      console.error('[sched.remove.err]', e);
      toasts.error('errors.scheduler.remove_failed');
      throw e;
    }
  }

  return { items, fetch, add, toggle, remove };
});

