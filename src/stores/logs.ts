

import { defineStore } from 'pinia';
import { computed, ref, onScopeDispose, getCurrentScope } from 'vue';
import type { LogRow } from '@/services/ipc/types';
import { useIpc } from '@/composables/useIpc';
import { useToasts } from '@/composables/useToasts';

type Level = 'TRACE' | 'DEBUG' | 'INFO' | 'WARN' | 'ERROR';

export const useLogsStore = defineStore('logs', () => {
  const { call, on } = useIpc();
  const toasts = useToasts();

  const entries = ref<LogRow[]>([]);
  const filters = ref<{ level: Set<Level>; q: string }>({ level: new Set<Level>(['INFO', 'WARN', 'ERROR']), q: '' });
  const tailing = ref(false);
  let un: (() => void) | null = null;

  const filtered = computed(() => {
    const levels = filters.value.level;
    const q = filters.value.q.trim().toLowerCase();
    return entries.value.filter(e => {
      const okLevel = levels.has(e.level as Level);
      if (!okLevel) return false;
      if (!q) return true;
      return (e.message?.toLowerCase()?.includes(q) || e.ctx_json?.toLowerCase()?.includes(q));
    });
  });

  function normalize(row: LogRow): LogRow & { ts: string } {
    return {
      ...row,
      ts: (row as any).ts ?? row.ts_utc,
    } as LogRow & { ts: string };
  }

  async function fetchRecent(limit = 200, jobId?: string) {
    console.debug('[logs.fetch.req]', { limit, jobId });
    try {
      const rows = await call('logs_recent', { limit, jobId: jobId ?? null });
      entries.value = rows.map(normalize);
      console.debug('[logs.fetch.ok]', { count: rows.length });
    } catch (e) {
      console.error('[logs.fetch.err]', e);
      toasts.error('errors.logs.fetch_failed');
      throw e;
    }
  }

  async function clearAll(): Promise<{ deleted: number; deleted_files: number }> {
    console.debug('[logs.clear.req]');
    try {
      const res = await call('logs_clear', {});
      entries.value = [];
      console.debug('[logs.clear.ok]', { deleted: res?.deleted ?? 0, deleted_files: res?.deleted_files ?? 0 });
      return { deleted: res?.deleted ?? 0, deleted_files: res?.deleted_files ?? 0 };
    } catch (e) {
      console.error('[logs.clear.err]', e);
      toasts.error('errors.logs.clear_failed');
      throw e;
    }
  }

  async function tailOn() {
    if (tailing.value) return;
    tailing.value = true;
    console.debug('[logs.tail.start]');
    un = await on('EVENT_LOG', (row: LogRow) => {
      entries.value.unshift(normalize(row));
      if (entries.value.length > 5000) entries.value.pop();
    });
  }

  function tailOff() {
    if (!tailing.value) return;
    console.debug('[logs.tail.stop]');
    un?.();
    un = null;
    tailing.value = false;
  }

  function applyFilters(next: Partial<{ level: Set<Level>; q: string }>) {
    filters.value = {
      level: next.level ?? filters.value.level,
      q: next.q ?? filters.value.q,
    };
  }

  if (getCurrentScope()) onScopeDispose(tailOff);

  return { entries, filters, tailing, filtered, fetchRecent, tailOn, tailOff, applyFilters, clearAll };
});

