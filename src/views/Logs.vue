<script setup lang="ts">
import { ref, computed, onMounted, onScopeDispose } from 'vue';
import { useI18n } from 'vue-i18n';
import { useLogsStore } from '@/stores/logs';
import '@/styles/Logs.scss';

type Level = 'TRACE'|'DEBUG'|'INFO'|'WARN'|'ERROR';
type LogRow = { id?: string|number; ts?: string; ts_utc?: string; level: Level; message: string; ctx?: Record<string, unknown> };

const { t, locale } = useI18n();
const logs = useLogsStore();

const q = ref('');
const showContext = ref(false);
const live = ref(true);
const levels = ref<Set<Level>>(new Set(['TRACE','DEBUG','INFO','WARN','ERROR']));
const pageSize = ref(250);
const flash = ref<string|undefined>();
const showConfirm = ref(false);
const deleting = ref(false);
let tmr: ReturnType<typeof setInterval>|null = null;


const levelInfo: Record<Level,{label:string;klass:string}> = {
  TRACE: { label: t('logs.level.trace'), klass: '' },
  DEBUG: { label: t('logs.level.debug'), klass: 'is-link' },
  INFO:  { label: t('logs.level.info'),  klass: 'is-info' },
  WARN:  { label: t('logs.level.warn'),  klass: 'is-warning' },
  ERROR: { label: t('logs.level.error'), klass: 'is-danger' }
};
const levelLabel = (lv: Level) => ({...levelInfo[lv], label: t(`logs.level.${lv.toLowerCase() as Lowercase<Level>}`)})


async function refresh(count = pageSize.value) {
  try { await logs.fetchRecent?.(count); } catch {}
}
onMounted(() => {
  void refresh();
  tmr = setInterval(() => { if (live.value) void refresh(); }, 2000);
});
onScopeDispose(() => { if (tmr) clearInterval(tmr); });


const entries = computed<LogRow[]>(() => (logs.entries ?? []) as LogRow[]);

function rowTs(r: LogRow): string {
  return r.ts ?? r.ts_utc ?? '';
}

const filtered = computed<LogRow[]>(() => {
  const text = q.value.trim().toLowerCase();
  const active = levels.value;
  const list = entries.value.filter(r => {
    if (!active.has(r.level)) return false;
    if (!text) return true;
    const hay = `${r.message ?? ''} ${JSON.stringify(r.ctx ?? {})}`.toLowerCase();
    return hay.includes(text);
  });
  return list.slice(0, pageSize.value);
});

const showingText = computed(() => {
  const from = filtered.value.length ? 1 : 0;
  const to = filtered.value.length;
  const total = entries.value.length;
  return t('logs.showing', { from, to, total });
});


function toggleLevel(lv: Level) {
  const s = new Set(levels.value);
  s.has(lv) ? s.delete(lv) : s.add(lv);
  levels.value = s;
}

async function copyVisible() {
  const rows = filtered.value.map(r => {
    const ctx = showContext.value ? JSON.stringify(r.ctx ?? {}) : '';
    return `[${new Date(rowTs(r)).toLocaleString()}] ${r.level} ${r.message}${ctx ? ' ' + ctx : ''}`;
  }).join('\n');
  try {
    await navigator.clipboard.writeText(rows);
    flash.value = t('logs.copy.ok', { count: filtered.value.length });
    setTimeout(() => (flash.value = undefined), 1800);
  } catch {
    console.warn('Clipboard copy failed');
  }
}

async function exportCSV() {
  const header = [
    t('logs.csv.id'), t('logs.csv.time'),
    t('logs.csv.level'), t('logs.csv.message'),
    ...(showContext.value ? [t('logs.csv.context')] : [])
  ];
  const body = filtered.value.map((r,i) => {
    const cells = [
      r.id ?? i+1,
      new Date(rowTs(r)).toISOString(),
      r.level,
      (r.message ?? '').replace(/\r?\n/g, ' '),
      ...(showContext.value ? [JSON.stringify(r.ctx ?? {})] : [])
    ];
    return cells.map(v =>
      typeof v === 'string' && (v.includes(',') || v.includes('"') || v.includes('\n'))
        ? `"${v.replace(/"/g,'""')}"`
        : String(v)
    ).join(',');
  });

  const content = [header.join(','), ...body].join('\n');

  const suggested = `logs_${new Date().toISOString().replace(/[:]/g, '-')}.csv`;
  const tryTauri = async (): Promise<boolean | undefined> => {
    try {
      const { save } = await import('@tauri-apps/plugin-dialog');
      const fs: any = await import('@tauri-apps/plugin-fs');
      const path = await save({ defaultPath: suggested, filters: [{ name: 'CSV', extensions: ['csv'] }] });
      if (path) { await fs.writeTextFile(path as string, content); return true; }
      return undefined;
    } catch {}
    return false;
  };

  const tauriResult = await tryTauri();
  if (tauriResult === true) {
    flash.value = t('logs.export.ok', { count: filtered.value.length });
    setTimeout(() => (flash.value = undefined), 1800);
    return;
  }
  if (tauriResult === undefined) {
    return;
  }

  try {
    const blob = new Blob([content], { type: 'text/csv;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url; a.download = `logs_${new Date().toISOString()}.csv`;
    document.body.appendChild(a); a.click(); a.remove();
    URL.revokeObjectURL(url);
    flash.value = t('logs.export.ok', { count: filtered.value.length });
    setTimeout(() => (flash.value = undefined), 1800);
  } catch (e) {
    console.error('[logs.export] fallback download failed', e);
  }
}

async function confirmClear() {
  if (deleting.value) return;
  deleting.value = true;
  try {
    const res = await logs.clearAll();
    flash.value = t('logs.clear.ok', { count: res.deleted, files: res.deleted_files });
    setTimeout(() => (flash.value = undefined), 1800);
  } finally {
    deleting.value = false;
    showConfirm.value = false;
  }
}
</script>

<template>
  <section class="section logs-view">
    <div class="container is-max-widescreen">

      <!-- Header -->
      <div class="logs-header fade-slide-up">
        <div>
          <h1 class="title is-3">{{ t('logs.title') }}</h1>
          <p class="subtitle is-6 has-text-muted">{{ showingText }}</p>
        </div>

        <div class="actions">
          <div class="field has-addons">
            <div class="control has-icons-left is-expanded">
              <input
                class="input is-rounded"
                :placeholder="t('logs.search_ph')"
                v-model="q"
                aria-label="Search"
              />
              <span class="icon is-left">
                <i class="mdi mdi-magnify" aria-hidden="true"></i>
              </span>
            </div>

            <div class="control">
              <button class="button is-light ripple" @click="live = !live" :aria-pressed="live">
                <span class="icon"><i :class="live ? 'mdi mdi-pause' : 'mdi mdi-play'"/></span>
                <span>{{ live ? t('logs.pause') : t('logs.live') }}</span>
              </button>
            </div>

            <div class="control">
              <button class="button is-light ripple" @click="refresh()">
                <span class="icon"><i class="mdi mdi-refresh"/></span>
                <span>{{ t('common.refresh') }}</span>
              </button>
            </div>

            <div class="control">
              <button class="button is-link is-light ripple" @click="copyVisible">
                <span class="icon"><i class="mdi mdi-content-copy"/></span>
                <span>{{ t('logs.copy_visible') }}</span>
              </button>
            </div>

            <div class="control">
              <button class="button is-primary is-light ripple" @click="exportCSV">
                <span class="icon"><i class="mdi mdi-file-delimited"/></span>
                <span>{{ t('logs.export_csv') }}</span>
              </button>
            </div>
            <div class="control">
              <button class="button is-danger is-light ripple" @click="showConfirm = true">
                <span class="icon"><i class="mdi mdi-trash-can-outline"/></span>
                <span>{{ t('logs.clear') }}</span>
              </button>
            </div>
          </div>
          <div v-if="flash" class="notification is-success is-light flash fade-in">{{ flash }}</div>
        </div>
      </div>

      <!-- Filters -->
      <div class="filters card fade-slide-up" style="--d:120ms">
        <div class="card-content">
          <div class="level is-mobile">
            <div class="level-left">
              <div class="level-item">
                <strong class="mr-2">{{ t('logs.filters') }}</strong>
              </div>
              <div class="level-item">
                <div class="tags are-medium is-justify-content-flex-start">
                  <a
                    v-for="lv in ['TRACE','DEBUG','INFO','WARN','ERROR']"
                    :key="lv"
                    class="tag is-rounded is-clickable"
                    :class="[ levelLabel(lv as Level).klass, { 'is-light': !levels.has(lv as Level) } ]"
                    @click="toggleLevel(lv as Level)"
                  >
                    {{ levelLabel(lv as Level).label }}
                  </a>
                </div>
              </div>
            </div>
            <div class="level-right">
              <label class="checkbox">
                <input type="checkbox" v-model="showContext" />
                <span class="ml-2">{{ t('logs.show_context') }}</span>
              </label>
            </div>
          </div>
        </div>
      </div>

      <!-- Table / List -->
      <div class="card logs-card fade-slide-up" style="--d:180ms">
        <header class="card-header">
          <p class="card-header-title">{{ t('logs.table.title') }}</p>
        </header>
        <div class="card-content">
          <div class="logs-table" role="table" aria-label="Audit Log">
            <div class="logs-thead" role="rowgroup">
              <div class="logs-row logs-head" role="row">
                <div class="cell level" role="columnheader">{{ t('logs.level.header') }}</div>
                <div class="cell time"  role="columnheader">{{ t('logs.time.header') }}</div>
                <div class="cell msg"   role="columnheader">{{ t('logs.message.header') }}</div>
                <div v-if="showContext" class="cell ctx" role="columnheader">{{ t('logs.context.header') }}</div>
              </div>
            </div>

            <transition-group name="fade-list" tag="div" class="logs-tbody" role="rowgroup">
              <div v-for="(r, i) in filtered" :key="(r.id ?? i)+'_'+r.ts" class="logs-row" role="row">
                <div class="cell level" role="cell">
                  <span class="tag is-light is-rounded" :class="levelLabel(r.level).klass">
                    {{ levelLabel(r.level).label }}
                  </span>
                </div>
                <div class="cell time" role="cell">{{ new Date(rowTs(r)).toLocaleString() }}</div>
                <div class="cell msg"  role="cell" :title="r.message">{{ r.message }}</div>
                <div v-if="showContext" class="cell ctx" role="cell">
                  <pre>{{ (r.ctx ? JSON.stringify(r.ctx, null, 2) : '') }}</pre>
                </div>
              </div>
            </transition-group>

            <div v-if="!filtered.length" class="logs-empty">
              <span class="icon"><i class="mdi mdi-text-box-remove-outline"/></span>
              <span>{{ t('logs.empty') }}</span>
            </div>
          </div>
        </div>
      </div>

      <div v-if="showConfirm" class="modal is-active">
        <div class="modal-background" @click="showConfirm = false"></div>
        <div class="modal-card">
          <header class="modal-card-head">
            <p class="modal-card-title">{{ t('logs.clear.title') }}</p>
            <button class="delete" aria-label="close" @click="showConfirm = false"></button>
          </header>
          <section class="modal-card-body">
            <p>{{ t('logs.clear.confirm') }}</p>
          </section>
          <footer class="modal-card-foot">
            <button class="button" @click="showConfirm = false">{{ t('common.cancel') }}</button>
            <button class="button is-danger" :class="{ 'is-loading': deleting }" @click="confirmClear">
              {{ t('logs.clear.confirm_cta') }}
            </button>
          </footer>
        </div>
      </div>

    </div>
  </section>
</template>

