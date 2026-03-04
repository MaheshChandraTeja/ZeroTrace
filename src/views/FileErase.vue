<script setup lang="ts">
import { ref, computed, onMounted, onScopeDispose, watch } from 'vue';
import { useRouter } from 'vue-router';
import { useI18n } from 'vue-i18n';
import type { UnlistenFn } from '@tauri-apps/api/event';
import { useIpc } from '@/composables/useIpc';
import { useSettingsStore } from '@/stores/settings';
import { useSchedulerStore } from '@/stores/scheduler';
import { useReportsStore } from '@/stores/reports';
import { useDragDrop } from '@/composables/useDragDrop';
import { nanoid } from 'nanoid';

import '@/styles/FileErase.scss';

const { t } = useI18n();
const router = useRouter();
const { call, on } = useIpc();
const settings = useSettingsStore();
const scheduler = useSchedulerStore();
const reports = useReportsStore();

const targets = ref<string[]>([]);
const dragging = ref(false);

type AlgorithmKey = 'dod'|'gutmann'|'nist'|'ata'|'crypto';
const algorithms: { key: AlgorithmKey; i18n: string; hintKey?: string; defaultPasses?: number }[] = [
  { key: 'dod',     i18n: 'erase.alg.dod',     hintKey: 'erase.alg.help', defaultPasses: 3 },
  { key: 'gutmann', i18n: 'erase.alg.gutmann', hintKey: 'erase.alg.help', defaultPasses: 35 },
  { key: 'nist',    i18n: 'erase.alg.nist',    hintKey: 'erase.alg.help', defaultPasses: 1 },
  { key: 'ata',     i18n: 'erase.alg.ata',     hintKey: 'erase.alg.help', defaultPasses: 1 },
  { key: 'crypto',  i18n: 'erase.alg.crypto',  hintKey: 'erase.alg.help', defaultPasses: 1 }
];
const alg = ref<AlgorithmKey>('dod');
const passes = ref<number>(algorithms.find(a => a.key === 'dod')?.defaultPasses ?? 3);
const verify = ref<'none'|'sample'|'full'>('sample');
const samplePct = ref<number>(1);
const parallel = ref<number>(2);
const randomize = ref<boolean>(true);
const safeListEnabled = ref<boolean>(true);
const deleteAfter = ref<boolean>(false);

function normalizePath(input: string): string {
  const p = (input ?? '').toString().trim();
  if (!p) return p;
  if (!p.startsWith('file://')) return p;
  try {
    const url = new URL(p);
    let pathname = decodeURIComponent(url.pathname || '');
    if (url.host) {
      return `//${url.host}${pathname}`;
    }
    if (/^\/[A-Za-z]:/.test(pathname)) {
      pathname = pathname.slice(1);
    }
    return pathname;
  } catch {
    return p;
  }
}

function normalizeTargets(list: string[]): string[] {
  const out: string[] = [];
  const seen = new Set<string>();
  for (const raw of list) {
    const p = normalizePath(raw);
    if (!p) continue;
    if (seen.has(p)) continue;
    seen.add(p);
    out.push(p);
  }
  return out;
}

function isAbsolutePath(input: string): boolean {
  const p = normalizePath(input);
  if (!p) return false;
  if (p.startsWith('/')) return true;
  if (/^[A-Za-z]:[\\/]/.test(p)) return true;
  if (/^\\\\\?\\[A-Za-z]:[\\/]/.test(p)) return true;
  if (/^\\\\\?\\UNC\\[^\\]+\\[^\\]+/.test(p)) return true;
  if (/^\\\\[^\\]+\\[^\\]+/.test(p)) return true;
  if (/^\/\/[^/]+\/[^/]+/.test(p)) return true;
  return false;
}

function isTauriEnv(): boolean {
  const w = window as any;
  return !!(w?.__TAURI__ || w?.__TAURI_INTERNALS__);
}

const schedMode = ref<'now'|'once'|'repeat'>('now');
const onceWhen = ref<string>('');
const repeatFreq = ref<'daily'|'weekly'>('daily');
const repeatTime = ref<string>('');
const repeatDays = ref<Set<number>>(new Set([1,2,3,4,5]));

const errorMsg = ref<string|undefined>();
const busy = ref(false);
const flash = ref<string|undefined>();
const jobStatus = ref<'IDLE'|'RUNNING'|'SUCCESS'|'FAILED'>('IDLE');
const jobError = ref<string|undefined>();
const currentJobId = ref<string | null>(null);
const currentRunId = ref<string | null>(null);
const progressPct = ref<number>(0);
const progressBytes = ref<{ done: number; total: number }>({ done: 0, total: 0 });
const progressMsg = ref<string>('');
let progressUnsub: UnlistenFn | null = null;
let statusUnsub: UnlistenFn | null = null;

const dnd = useDragDrop(
  {
    get safeList() {
      return safeListEnabled.value ? (settings.safety.safeListPaths ?? []) : [];
    }
  } as any,
  ({ paths }) => {
    const s = new Set(targets.value);
    for (const p of paths) s.add(p);
    targets.value = normalizeTargets(Array.from(s));
    errorMsg.value = undefined;
    debugState('dnd');
  }
);
onMounted(async () => {
  try { await scheduler.fetch(); } catch {}
  await ensureJobListeners();
});
onScopeDispose(() => {
  progressUnsub?.();
  statusUnsub?.();
});

function formatBytes(n: number): string {
  const v = Number.isFinite(n) ? n : 0;
  const u = ['B', 'KB', 'MB', 'GB', 'TB'];
  let i = 0; let x = v;
  while (x >= 1024 && i < u.length - 1) { x /= 1024; i++; }
  return `${x.toFixed(1)} ${u[i]}`;
}

async function ensureJobListeners() {
  if (progressUnsub && statusUnsub) return;
  progressUnsub = await on('EVENT_PROGRESS' as any, (p: any) => {
    if (!currentJobId.value || p?.job_id !== currentJobId.value) return;
    jobStatus.value = 'RUNNING';
    const pct = typeof p.percent === 'number'
      ? p.percent
      : (p.bytes_total ? (p.bytes_done / p.bytes_total) * 100 : 0);
    progressPct.value = Math.max(0, Math.min(100, pct));
    progressBytes.value = { done: p.bytes_done ?? 0, total: p.bytes_total ?? 0 };
    progressMsg.value = String(p.message ?? '');
  });
  statusUnsub = await on('EVENT_JOB_STATUS' as any, (s: any) => {
    if (!currentJobId.value || s?.job_id !== currentJobId.value) return;
    if (typeof s?.status === 'string') {
      if (s.status === 'SUCCESS') {
        jobStatus.value = 'SUCCESS';
        jobError.value = undefined;
        flash.value = t('erase.actions.completed_ok');
        if (deleteAfter.value) {
          targets.value = [];
        }
      } else {
        jobStatus.value = 'FAILED';
        jobError.value = `Job ${String(s.status).toLowerCase()}`;
      }
      return;
    }
    if (typeof s?.message === 'string') {
      jobStatus.value = 'FAILED';
      jobError.value = s.message;
    }
  });
}

const targetCount = computed(() => targets.value.length);
const canVerifyPct = computed(() => verify.value === 'sample');
const canSetPasses = computed(() => alg.value !== 'ata');
const canStart = computed(() =>
  !busy.value &&
  jobStatus.value !== 'RUNNING' &&
  targetCount.value > 0 &&
  (schedMode.value !== 'once' || !!onceWhen.value)
);
const dayLabels = computed(() => ([
  t('common.days.sun_short'),
  t('common.days.mon_short'),
  t('common.days.tue_short'),
  t('common.days.wed_short'),
  t('common.days.thu_short'),
  t('common.days.fri_short'),
  t('common.days.sat_short'),
]));

function debugState(source: string, extra?: Record<string, unknown>) {
  const nonAbs = targets.value.filter((p) => !isAbsolutePath(p));
  console.log('[FileErase]', source, {
    selected: targets.value,
    absoluteCount: targets.value.length - nonAbs.length,
    nonAbsolute: nonAbs,
    alg: alg.value,
    passes: canSetPasses.value ? passes.value : '(fixed by alg)',
    verify: verify.value,
    samplePct: samplePct.value,
    randomize: randomize.value,
    safeListEnabled: safeListEnabled.value,
    deleteAfter: deleteAfter.value,
    schedule: {
      mode: schedMode.value,
      onceWhen: onceWhen.value,
      repeatFreq: repeatFreq.value,
      repeatTime: repeatTime.value,
      repeatDays: Array.from(repeatDays.value),
    },
    ...extra,
  });
}

watch(passes, () => debugState('passes-change'));
watch(verify, () => debugState('verify-change'));
watch(samplePct, () => debugState('samplePct-change'));

function setAlg(a: AlgorithmKey) {
  alg.value = a;
  const meta = algorithms.find(x => x.key === a);
  if (meta?.defaultPasses && canSetPasses.value) passes.value = meta.defaultPasses;
  debugState('setAlg');
}

const fileInput = ref<HTMLInputElement | null>(null);
async function openFilePicker() {
  if (!isTauriEnv()) {
    fileInput.value?.click();
    return;
  }
  const addTargets = (list: string[]) => {
    const s = new Set(targets.value);
    for (const p of list) s.add(p);
    targets.value = normalizeTargets(Array.from(s));
    errorMsg.value = undefined;
    debugState('picker:add', { count: list.length });
  };
  try {
    const { open } = await import('@tauri-apps/plugin-dialog');
    const picked = await open({ multiple: true, directory: false });
    const list = Array.isArray(picked) ? (picked as string[]) : (picked ? [picked as string] : []);
    if (list.length) { console.debug('[picker] plugin-dialog'); addTargets(list); return; }
  } catch (e) {
    console.error('[picker] native dialog unavailable', { plugin_dialog: e });
    errorMsg.value = 'Native picker unavailable. Check dialog permissions and restart the app.';
  }
}
function onInputFiles(e: Event) {
  const input = e.target as HTMLInputElement;
  const files = Array.from(input.files ?? []);
  const s = new Set(targets.value);
  for (const f of files) {
    const anyF = f as any;
    const p = anyF?.path || anyF?.webkitRelativePath || f.name;
    s.add(p);
  }
  targets.value = normalizeTargets(Array.from(s));
  (e.target as HTMLInputElement).value = '';
  debugState('input');
}

function removeTarget(p: string) {
  targets.value = targets.value.filter(x => x !== p);
}
function clearTargets() { targets.value = []; }

function toggleDay(d: number) {
  const s = new Set(repeatDays.value);
  s.has(d) ? s.delete(d) : s.add(d);
  repeatDays.value = s;
}

type ErasePlan = Record<string, unknown>;
function buildSoftwarePasses() {
  const count = canSetPasses.value ? passes.value : 1;
  const v = verify.value === 'full';
  const out: Array<{ pattern: any; verify: boolean }> = [];
  if (alg.value === 'dod') {
    const seq = [ { kind: 'ONES' }, { kind: 'ZERO' }, { kind: 'RANDOM' } ];
    for (let i = 0; i < count; i++) out.push({ pattern: seq[i % seq.length], verify: v });
  } else if (alg.value === 'nist') {
    out.push({ pattern: { kind: 'ZERO' }, verify: v });
  } else if (alg.value === 'gutmann') {
    for (let i = 0; i < count; i++) out.push({ pattern: { kind: 'RANDOM' }, verify: v });
  } else {
    for (let i = 0; i < count; i++) out.push({ pattern: { kind: 'ZERO' }, verify: v });
  }
  if (randomize.value) {
    out.sort(() => Math.random() - 0.5);
  }
  return out;
}

function buildPlan(jobId: string) {
  const sampleCount = Math.max(1, Math.min(1024, Math.round((samplePct.value || 1) * 10)));
  const sampleLen = 4096;
  return {
    job_id: jobId,
    name: 'FileErase',
    targets: targets.value.map(p => ({ type: 'FILE', path: p })),
    passes: buildSoftwarePasses(),
    chunk_size: undefined as unknown as number | undefined,
    delete_after: deleteAfter.value,
    verify_sample: deleteAfter.value && verify.value === 'sample'
      ? { count: sampleCount, sample_len: sampleLen }
      : undefined,
  } as any;
}

function buildSchedule() {
  if (schedMode.value === 'now') return null;

  if (schedMode.value === 'once') {
    const when = new Date(onceWhen.value);
    return { kind: 'once', at: when.toISOString() };
  } else {
    const [hh, mm] = repeatTime.value.split(':').map(x => parseInt(x || '0', 10));
    return {
      kind: 'repeat',
      freq: repeatFreq.value,
      time: { hour: hh || 0, minute: mm || 0 },
      days: repeatFreq.value === 'weekly' ? Array.from(repeatDays.value).sort() : undefined
    };
  }
}

function validate(): boolean {
  if (!targets.value.length) {
    errorMsg.value = t('erase.errors.no_targets');
    return false;
  }
  if (schedMode.value === 'once') {
    const when = new Date(onceWhen.value);
    if (isNaN(+when) || when.getTime() < Date.now()) {
      errorMsg.value = t('erase.errors.when_past');
      return false;
    }
  }
  errorMsg.value = undefined;
  return true;
}

const holding = ref(false);
const holdPct = ref(0);
let holdTimer: number | null = null;
function onHoldDown() {
  if (!canStart.value) return;
  holding.value = true;
  holdPct.value = 0;
  const start = performance.now();
  const step = () => {
    if (!holding.value) return;
    const dt = performance.now() - start;
    holdPct.value = Math.min(100, (dt / 1200) * 100);
    if (holdPct.value < 100) {
      holdTimer = window.setTimeout(step, 16) as unknown as number;
    } else {
      void submit();
    }
  };
  step();
}
function onHoldUp() {
  holding.value = false;
  holdPct.value = 0;
  if (holdTimer) { clearTimeout(holdTimer); holdTimer = null; }
}

async function submit() {
  if (!validate()) return;
  busy.value = true;
  errorMsg.value = undefined;
  try {
    debugState('submit:begin');
    async function ensureAbsoluteTargets(): Promise<boolean> {
      if (!isTauriEnv()) return false;
      targets.value = normalizeTargets(targets.value);
      let invalid = targets.value.filter(p => !isAbsolutePath(p));
      if (!invalid.length) return true;
      try {
        const { open } = await import('@tauri-apps/plugin-dialog');
        const picked = await open({ multiple: true, directory: false });
        const list = Array.isArray(picked) ? picked as string[] : (picked ? [picked as string] : []);
        if (list.length) {
          const s = new Set<string>(targets.value.filter(isAbsolutePath));
          for (const p of list) s.add(p);
          targets.value = normalizeTargets(Array.from(s));
          debugState('submit:ensureAbsolute:plugin', { added: list.length });
          invalid = targets.value.filter(p => !isAbsolutePath(p));
          if (!invalid.length) return true;
        }
      } catch {}
      invalid = targets.value.filter(p => !isAbsolutePath(p));
      if (invalid.length) {
        debugState('submit:ensureAbsolute:invalid', { invalid: invalid.slice(0, 5) });
      }
      return false;
    }
    const ready = await ensureAbsoluteTargets();
    if (!ready) {
      const invalid = targets.value.filter(p => !isAbsolutePath(p));
      const sample = invalid.slice(0, 3).join(', ');
      errorMsg.value = invalid.length
        ? t('erase.errors.paths_not_absolute', { sample })
        : t('erase.errors.need_absolute_paths');
      return;
    }
    const schedule = buildSchedule();
    const runDeleteAfter = deleteAfter.value;
    const job_id = nanoid();
    const plan = buildPlan(job_id);
    console.log('[FileErase] plan', plan);
    await ensureJobListeners();
    currentJobId.value = job_id;
    currentRunId.value = null;
    jobError.value = undefined;
    progressPct.value = 0;
    progressBytes.value = { done: 0, total: 0 };
    progressMsg.value = '';

    if (schedule) {
      await call('plan_save' as any, { jobId: job_id, name: 'FileErase', plan } as any);
      if (schedMode.value === 'repeat') {
        const [hh, mm] = (repeatTime.value || '00:00').split(':').map(x => parseInt(x || '0', 10));
        let dow = '';
        if (repeatFreq.value === 'weekly') {
          const days = Array.from(repeatDays.value).map(d => d + 1).sort((a, b) => a - b);
          dow = days.join(',');
        }
        const cron = `${mm} ${hh} * * ${repeatFreq.value === 'weekly' ? (dow || '*') : '*'}`;
        await scheduler.add({ cron, job_id, enabled: true } as any);
        flash.value = t('erase.actions.scheduled_ok');
        jobStatus.value = 'IDLE';
      } else {
        const when = new Date(onceWhen.value);
        const cron = `once:${when.toISOString()}`;
        await scheduler.add({ cron, job_id, enabled: true } as any);
        flash.value = t('erase.actions.scheduled_ok');
        jobStatus.value = 'IDLE';
      }
    } else {
      const runId = await call('job_start' as any, { jobId: job_id, plan } as any);
      currentRunId.value = runId as string;
      jobStatus.value = 'RUNNING';
      flash.value = t('erase.actions.started_ok');
    }

    if (verify.value !== 'none') {
      const un = await on('EVENT_JOB_STATUS' as any, async (s: any) => {
        if (s?.job_id === job_id && s?.status === 'SUCCESS') {
          try {
            if (runDeleteAfter) {
              flash.value = t('erase.actions.verify_before_delete');
              return;
            }
            let ok = false;
            if (verify.value === 'sample') {
              const sampleLen = 4096;
              const count = Math.max(1, Math.min(1024, Math.round((samplePct.value || 1) * 10)));
              const rep = await call('verify_sample_cmd' as any, { targets: plan.targets, count, sampleLen } as any);
              ok = !!(rep as any)?.ok;
            } else if (verify.value === 'full') {
              const rep = await call('verify_full_cmd' as any, { targets: plan.targets, expect: null } as any);
              ok = !!(rep as any)?.ok;
            }
            if (ok) {
              const runIdForCert = s?.run_id || currentRunId.value || 'run-latest';
              await reports.issueCertificate(job_id, runIdForCert, '');
            }
          } finally {
            (un as any)();
          }
        }
      });
    }
    holding.value = false;
    holdPct.value = 0;
  } catch (e) {
    console.error(e);
    if ((e as any)?.message === 'E_PATHS_NOT_ABSOLUTE') {
      errorMsg.value = 'Please use native drag/drop or the picker to select real file paths.';
    } else {
      errorMsg.value = t('erase.errors.generic');
    }
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <section class="section file-erase">
    <div class="container is-max-widescreen">

      <!-- Header -->
      <div class="fe-header fade-slide-up">
        <div>
          <h1 class="title is-3">{{ t('erase.title') }}</h1>
          <p class="subtitle is-6 has-text-muted">{{ t('erase.subtitle') }}</p>
        </div>
        <div class="actions">
          <div class="buttons">
            <button class="button is-link is-light ripple" @click="openFilePicker">
              <span class="icon"><i class="mdi mdi-file-plus-outline" /></span>
              <span>{{ t('erase.pick') }}</span>
            </button>
            <button v-if="targets.length" class="button is-light ripple" @click="clearTargets">
              <span class="icon"><i class="mdi mdi-backspace-reverse-outline" /></span>
              <span>{{ t('erase.targets.clear') }}</span>
            </button>
          </div>
        </div>
        <input
          ref="fileInput"
          type="file"
          multiple
          style="display:none"
          @change="onInputFiles"
        />
      </div>

      <!-- Drag & Drop Zone -->
        <div
          class="dropzone card fade-slide-up"
          :class="{ 'is-dragover': dragging }"
          @dragenter.prevent="dragging=true"
          @dragover.prevent="dragging=true"
          @dragleave.prevent="dragging=false"
          @drop.prevent="dragging=false"
          :ref="dnd.bindFallback"
        >
        <div class="card-content">
          <div class="dz-inner">
            <span class="icon is-large"><i class="mdi mdi-download-circle-outline"/></span>
            <div class="texts">
              <p class="title is-5">{{ t('erase.drag_title') }}</p>
              <p class="subtitle is-6 has-text-muted">{{ t('erase.drag_hint') }}</p>
            </div>
            <button class="button is-primary is-light ripple" @click="openFilePicker">
              {{ t('erase.pick') }}
            </button>
          </div>
          <p class="has-text-muted is-size-7 mt-2">
            {{ t('erase.drop_hint_tauri') }}
          </p>
          <p class="has-text-grey is-size-7 mt-1">
            <span class="icon-text">
              <span class="icon"><i :class="dnd.nativeActive ? 'mdi mdi-check-circle-outline' : 'mdi mdi-alert-circle-outline'"/></span>
              <span>{{ dnd.nativeActive ? t('erase.drop.native_active') : t('erase.drop.browser_fallback') }}</span>
            </span>
          </p>
        </div>
      </div>

      <!-- Selected Targets -->
      <div class="card fade-slide-up" style="--d:120ms">
        <header class="card-header">
          <p class="card-header-title">{{ t('erase.targets.title') }}</p>
        </header>
        <div class="card-content">
          <div v-if="!targets.length" class="empty">
            <span class="icon"><i class="mdi mdi-folder-remove-outline"/></span>
            <span>{{ t('erase.targets.empty') }}</span>
          </div>
          <div v-else class="tags are-medium targets">
            <span v-for="p in targets" :key="p" class="tag is-rounded is-light target-pill" :title="p">
              <span class="truncate">{{ p }}</span>
              <button class="delete is-small" @click="removeTarget(p)" aria-label="remove"></button>
            </span>
          </div>
        </div>
      </div>

      <!-- Algorithm & Options -->
      <div class="columns is-multiline fade-slide-up" style="--d:180ms">
        <div class="column is-12-tablet is-6-desktop">
          <div class="card">
            <header class="card-header">
              <p class="card-header-title">{{ t('erase.alg.title') }}</p>
            </header>
            <div class="card-content">
              <div class="field">
                <div class="control">
                  <div class="select is-fullwidth">
                    <select v-model="alg" @change="setAlg(alg)">
                      <option v-for="a in algorithms" :key="a.key" :value="a.key">
                        {{ t(a.i18n) }}
                      </option>
                    </select>
                  </div>
                </div>
                <p class="help">{{ t('erase.alg.help') }}</p>
              </div>

              <div class="field" v-if="canSetPasses">
                <label class="label">{{ t('erase.options.passes') }}</label>
                <div class="control">
                  <input class="input" type="number" min="1" max="99" v-model.number="passes" />
                </div>
              </div>

              <div class="field">
                <label class="label">{{ t('erase.options.verify') }}</label>
                <div class="control">
                  <div class="select is-fullwidth">
                    <select v-model="verify">
                      <option value="none">{{ t('erase.options.verify.none') }}</option>
                      <option value="sample">{{ t('erase.options.verify.sample') }}</option>
                      <option value="full">{{ t('erase.options.verify.full') }}</option>
                    </select>
                  </div>
                </div>
              </div>

              <div class="field" v-if="canVerifyPct">
                <label class="label">{{ t('erase.options.sample_pct') }}</label>
                <div class="control">
                  <input class="input" type="number" min="1" max="100" v-model.number="samplePct" />
                </div>
                <p class="help">{{ t('erase.options.sample_hint') }}</p>
              </div>
            </div>
          </div>
        </div>

        <div class="column is-12-tablet is-6-desktop">
          <div class="card">
            <header class="card-header">
              <p class="card-header-title">{{ t('erase.options.title') }}</p>
            </header>
            <div class="card-content">
              <div class="field">
                <label class="label">{{ t('erase.options.parallel') }}</label>
                <div class="control">
                  <input class="input" type="number" min="1" max="16" v-model.number="parallel" :disabled="true" />
                </div>
                <p class="help is-warning">{{ t('erase.options.parallel_help') }}</p>
              </div>

              <div class="field">
                <label class="checkbox">
                  <input type="checkbox" v-model="randomize" />
                  <span class="ml-2">{{ t('erase.options.random') }}</span>
                </label>
              </div>

              <div class="field">
                <label class="checkbox">
                  <input type="checkbox" v-model="safeListEnabled" />
                  <span class="ml-2">{{ t('erase.options.safe_list') }}</span>
                </label>
              </div>

              <div class="field">
                <label class="checkbox">
                  <input type="checkbox" v-model="deleteAfter" />
                  <span class="ml-2">{{ t('erase.options.delete_after') }}</span>
                </label>
                <p class="help">{{ t('erase.options.delete_help') }}</p>
              </div>
            </div>
          </div>
        </div>
      </div>

      <!-- Scheduler -->
      <div class="card fade-slide-up" style="--d:240ms">
        <header class="card-header">
          <p class="card-header-title">{{ t('erase.schedule.title') }}</p>
        </header>
        <div class="card-content">
          <div class="field">
            <div class="buttons has-addons">
              <button class="button" :class="{ 'is-primary': schedMode==='now' }" @click="schedMode='now'">
                {{ t('erase.schedule.mode.now') }}
              </button>
              <button class="button" :class="{ 'is-primary': schedMode==='once' }" @click="schedMode='once'">
                {{ t('erase.schedule.mode.once') }}
              </button>
              <button class="button" :class="{ 'is-primary': schedMode==='repeat' }" @click="schedMode='repeat'">
                {{ t('erase.schedule.mode.repeat') }}
              </button>
            </div>
          </div>

          <div v-if="schedMode==='once'" class="columns is-mobile">
            <div class="column is-12">
              <label class="label">{{ t('erase.schedule.once.when') }}</label>
              <input class="input" type="datetime-local" v-model="onceWhen" />
            </div>
          </div>

          <div v-if="schedMode==='repeat'">
            <div class="columns">
              <div class="column is-4">
                <label class="label">{{ t('erase.schedule.repeat.freq') }}</label>
                <div class="select is-fullwidth">
                  <select v-model="repeatFreq">
                    <option value="daily">{{ t('erase.schedule.repeat.daily') }}</option>
                    <option value="weekly">{{ t('erase.schedule.repeat.weekly') }}</option>
                  </select>
                </div>
              </div>
              <div class="column is-4">
                <label class="label">{{ t('erase.schedule.repeat.time') }}</label>
                <input class="input" type="time" v-model="repeatTime" />
              </div>
              <div class="column is-4" v-if="repeatFreq==='weekly'">
                <label class="label">{{ t('erase.schedule.repeat.days') }}</label>
                <div class="buttons are-small are-normal wrap">
                  <button v-for="d in 7" :key="d-1"
                    class="button is-light"
                    :class="{ 'is-primary': repeatDays.has(d-1) }"
                    @click="toggleDay(d-1)"
                  >
                    {{ dayLabels[d-1] }}
                  </button>
                </div>
              </div>
            </div>
          </div>

        </div>
      </div>

      <!-- Existing Schedules -->
      <div class="card fade-slide-up" style="--d:260ms">
        <header class="card-header">
          <p class="card-header-title">{{ t('scheduler.list.title') }}</p>
        </header>
        <div class="card-content">
          <div v-if="!scheduler.items.length" class="has-text-muted is-size-7">{{ t('scheduler.list.none') }}</div>
          <table v-else class="table is-fullwidth is-narrow">
            <thead>
              <tr>
                <th>{{ t('scheduler.list.cron') }}</th>
                <th>{{ t('scheduler.list.job_id') }}</th>
                <th>{{ t('scheduler.list.enabled') }}</th>
                <th></th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="it in scheduler.items" :key="it.id">
                <td><code>{{ it.cron }}</code></td>
                <td><code>{{ it.job_id }}</code></td>
                <td>
                  <label class="checkbox">
                    <input type="checkbox" :checked="it.enabled" @change="(e:any) => scheduler.toggle(it.id, e.target.checked)" />
                  </label>
                </td>
                <td>
                  <button class="button is-small is-light" @click="scheduler.remove(it.id)">
                    <span class="icon"><i class="mdi mdi-delete-outline"/></span>
                  </button>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <!-- Errors / Flash -->
      <p v-if="errorMsg" class="notification is-danger is-light mt-3 fade-in">{{ errorMsg }}</p>
      <p v-if="flash" class="notification is-success is-light mt-3 fade-in">{{ flash }}</p>

      <!-- Job Status -->
      <div v-if="currentJobId" class="card fade-slide-up" style="--d:280ms">
        <header class="card-header">
          <p class="card-header-title">{{ t('erase.status.title') }}</p>
        </header>
        <div class="card-content">
          <div class="level is-mobile">
            <div class="level-left">
              <div class="level-item">
                <span class="tag is-light" :class="{
                  'is-info': jobStatus==='RUNNING',
                  'is-success': jobStatus==='SUCCESS',
                  'is-danger': jobStatus==='FAILED',
                }">{{ jobStatus }}</span>
              </div>
              <div class="level-item">
                <span class="is-size-7 has-text-grey mr-1">{{ t('erase.status.job') }}</span>
                <code>{{ currentJobId }}</code>
              </div>
              <div class="level-item" v-if="currentRunId">
                <span class="is-size-7 has-text-grey mr-1">{{ t('erase.status.run') }}</span>
                <code>{{ currentRunId }}</code>
              </div>
            </div>
            <div class="level-right" v-if="progressMsg">
              <span class="is-size-7 has-text-grey">{{ progressMsg }}</span>
            </div>
          </div>
          <progress class="progress is-primary" :value="progressPct" max="100"></progress>
          <p v-if="progressBytes.total" class="is-size-7 has-text-grey">
            {{ formatBytes(progressBytes.done) }} / {{ formatBytes(progressBytes.total) }}
          </p>
          <p v-if="jobError" class="notification is-danger is-light mt-2">{{ jobError }}</p>
        </div>
      </div>

      <!-- Start -->
      <div class="start-row fade-slide-up" style="--d:300ms">
        <button
          class="button is-danger is-medium ripple hold"
          :disabled="!canStart"
          @mousedown="onHoldDown" @touchstart.prevent="onHoldDown"
          @mouseup="onHoldUp" @mouseleave="onHoldUp" @touchend="onHoldUp" @touchcancel="onHoldUp"
        >
          <span class="icon"><i class="mdi mdi-alert-decagram-outline"/></span>
          <span>{{ busy ? t('erase.actions.planning') : t('erase.actions.hold') }}</span>
        </button>
        <progress class="progress is-danger hold-progress" :value="holdPct" max="100"></progress>

        <button class="button is-light is-medium ml-2" @click="router.push({ name: 'jobs' })">
          <span class="icon"><i class="mdi mdi-progress-clock"/></span>
          <span>{{ t('erase.actions.cancel') }}</span>
        </button>
      </div>

    </div>
  </section>
</template>

