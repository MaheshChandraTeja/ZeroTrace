<template>
  <div class="box">
    <div class="is-flex is-justify-content-space-between is-align-items-center mb-2">
      <strong>{{ $t('logs.table.title') }}</strong>
      <div class="buttons are-small">
        <button class="button" @click="$emit('refresh')">{{ $t('common.refresh') }}</button>
        <button class="button" @click="copyAll">{{ $t('logs.copy_visible') }}</button>
      </div>
    </div>

    <LogFilters @change="onFilter" @export="exportSlice" />

    <div class="table-container" ref="scrollRef" @scroll.passive="onScroll">
      <table class="table is-fullwidth is-narrow is-striped is-hoverable">
        <thead class="zt-sticky">
          <tr>
            <th class="is-size-7">{{ $t('logs.level.header') }}</th>
            <th class="is-size-7">{{ $t('logs.time.header') }}</th>
            <th class="is-size-7">{{ $t('logs.message.header') }}</th>
            <th class="is-size-7">{{ $t('logs.context.header') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="row in visible" :key="row.id">
            <td>
              <span class="tag is-light" :class="levelClass(row.level)">{{ row.level }}</span>
            </td>
            <td class="is-size-7 has-text-grey">{{ row.ts_utc }}</td>
            <td><code class="zt-wrap">{{ row.message }}</code></td>
            <td class="is-size-7">
              <code class="zt-wrap">{{ row.ctx_json ?? '' }}</code>
            </td>
          </tr>
          <tr v-if="visible.length === 0">
            <td colspan="4" class="has-text-centered has-text-grey">
              {{ $t('logs.empty') }}
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <nav class="level is-mobile mt-2">
      <div class="level-left">
        <span class="is-size-7 has-text-grey">
          {{ $t('logs.showing', { from: start + 1, to: Math.min(end, rows.length), total: rows.length }) }}
        </span>
      </div>
      <div class="level-right buttons are-small">
        <button class="button" :disabled="start === 0" @click="pagePrev">{{ $t('common.prev') }}</button>
        <button class="button" :disabled="end >= rows.length" @click="pageNext">{{ $t('common.next') }}</button>
      </div>
    </nav>
  </div>
</template>

<script setup lang="ts">


import { computed, ref, watch } from 'vue';
import LogFilters from './LogFilters.vue';
import type { LogRow } from '@/services/ipc/types';
import { useToasts } from '@/composables/useToasts';
import { toCsvUrl } from '@/services/exports/csv';
import { toJsonUrl } from '@/services/exports/json';

const props = defineProps<{ rows: LogRow[] }>();
defineEmits<{ (e: 'refresh'): void }>();

const toasts = useToasts();

const pageSize = ref(200);
const start = ref(0);
const end = computed(() => Math.min(start.value + pageSize.value, rows.value.length));
const rows = computed(() => props.rows ?? []);
const visible = computed(() => rows.value.slice(start.value, end.value));

function onFilter(v: { level: Set<'TRACE'|'DEBUG'|'INFO'|'WARN'|'ERROR'>; q: string }) {
  console.debug('[logs.filters.changed]', { levels: Array.from(v.level), q: v.q });
  toasts.info('logs.filters.applied');
}

function levelClass(l: string) {
  switch (l) {
    case 'ERROR': return 'is-danger';
    case 'WARN': return 'is-warning';
    case 'INFO': return 'is-info';
    case 'DEBUG': return 'is-link';
    default: return '';
  }
}

function pagePrev() {
  start.value = Math.max(0, start.value - pageSize.value);
}
function pageNext() {
  start.value = Math.min(Math.max(0, rows.value.length - pageSize.value), start.value + pageSize.value);
}

const scrollRef = ref<HTMLElement | null>(null);
function onScroll() {
}

async function exportSlice() {
  try {
    const slice = visible.value;
    if (slice.length === 0) {
      toasts.warning('logs.export.empty');
      return;
    }
    const j = toJsonUrl(slice);
    const c = toCsvUrl(slice, {
      headers: [
        { key: 'id', i18nKey: 'logs.csv.id' },
        { key: 'ts_utc', i18nKey: 'logs.csv.time' },
        { key: 'level', i18nKey: 'logs.csv.level' },
        { key: 'message', i18nKey: 'logs.csv.message' },
        { key: 'ctx_json', i18nKey: 'logs.csv.context' },
      ],
      bom: true,
    });
    const a1 = document.createElement('a'); a1.href = j.url; a1.download = 'logs.json'; a1.click(); j.revoke();
    const a2 = document.createElement('a'); a2.href = c.url; a2.download = 'logs.csv'; a2.click(); c.revoke();
    toasts.success('logs.export.ok', { count: slice.length });
  } catch (e) {
    console.error('[logs.export.err]', e);
    toasts.error('errors.logs.export_failed');
  }
}

function copyAll() {
  try {
    const txt = visible.value.map(r => `[${r.ts_utc}] ${r.level} ${r.message}`).join('\n');
    navigator.clipboard.writeText(txt);
    toasts.success('logs.copy.ok', { count: visible.value.length });
  } catch (e) {
    console.error('[logs.copy.err]', e);
    toasts.error('errors.logs.copy_failed');
  }
}

watch(rows, () => {
  start.value = 0;
});
</script>

<style scoped>
.table-container { max-height: 48vh; overflow: auto; }
.zt-sticky { position: sticky; top: 0; background: white; z-index: 1; }
.zt-wrap { white-space: pre-wrap; word-break: break-word; }
</style>

