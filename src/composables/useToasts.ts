

import { computed, reactive } from 'vue';

export type ToastKind = 'info' | 'success' | 'warning' | 'error';

export interface ToastInput {
  
  key: string;
  
  meta?: Record<string, unknown>;
  
  kind?: ToastKind;
  
  id?: string;
  
  ttlMs?: number;
}

export interface Toast extends Required<Omit<ToastInput, 'ttlMs' | 'id'>> {
  id: string;
  ttlMs: number;
  
  ts: number;
}

const state = reactive({
  items: [] as Toast[],
});

function dedupeKey(t: ToastInput) {
  return `${t.kind ?? 'info'}|${t.key}`;
}


function push(input: ToastInput): string {
  const id = input.id ?? Math.random().toString(36).slice(2);
  const item: Toast = {
    id,
    key: input.key,
    meta: input.meta ?? {},
    kind: input.kind ?? 'info',
    ttlMs: input.ttlMs ?? 4000,
    ts: Date.now(),
  };

  const dk = dedupeKey(input);
  const existingIdx = state.items.findIndex((x) => dedupeKey(x) === dk);
  if (existingIdx >= 0) {
    state.items[existingIdx].ts = Date.now();
    state.items[existingIdx].meta = item.meta;
    return state.items[existingIdx].id;
  }

  state.items.push(item);
  scheduleSweep();
  return id;
}

let sweepTimer: number | null = null;
function scheduleSweep() {
  if (sweepTimer != null) return;
  sweepTimer = window.setTimeout(() => {
    sweepTimer = null;
    const now = Date.now();
    state.items = state.items.filter((t) => now - t.ts < t.ttlMs);
    if (state.items.length > 0) scheduleSweep();
  }, 500);
}

function dismiss(id: string) {
  state.items = state.items.filter((t) => t.id !== id);
}

function clear(kind?: ToastKind) {
  state.items = kind ? state.items.filter((t) => t.kind !== kind) : [];
}

export function useToasts() {
  return {
    items: computed(() => state.items),
    push,
    dismiss,
    clear,
    info: (key: string, meta?: Record<string, unknown>, ttlMs?: number) => push({ key, meta, ttlMs, kind: 'info' }),
    success: (key: string, meta?: Record<string, unknown>, ttlMs?: number) => push({ key, meta, ttlMs, kind: 'success' }),
    warning: (key: string, meta?: Record<string, unknown>, ttlMs?: number) => push({ key, meta, ttlMs, kind: 'warning' }),
    error: (key: string, meta?: Record<string, unknown>, ttlMs?: number) => push({ key, meta, ttlMs, kind: 'error' }),
  };
}

