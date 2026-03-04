<template>
  <section class="section page-reports">
    <div class="container reports-shell">
      <Toolbar>
        <template #left><h2 class="title is-4">{{ $t('reports.title') }}</h2></template>
        <template #right>
          <div class="field has-addons">
            <p class="control">
              <input class="input is-small" v-model.trim="planId" :placeholder="$t('reports.plan_id_ph')" />
            </p>
            <p class="control">
              <button class="button is-small" @click="load">{{ $t('common.load') }}</button>
            </p>
            <p class="control">
              <button class="button is-small" @click="exportPdf" :disabled="!planId">{{ $t('reports.export_pdf') }}</button>
            </p>
            <p class="control">
              <button class="button is-small" @click="exportCsv" :disabled="!planId">{{ $t('reports.export_csv') }}</button>
            </p>
            <p class="control">
              <button class="button is-small" @click="exportJson" :disabled="!planId">{{ $t('reports.export_json') }}</button>
            </p>
          </div>
          <div class="field has-addons mt-2">
            <p class="control">
              <input
                class="input is-small"
                v-model.trim="exportDir"
                :placeholder="$t('reports.export_folder_ph')"
              />
            </p>
            <p class="control">
              <button class="button is-small" @click="pickExportFolder">{{ $t('reports.export_pick') }}</button>
            </p>
            <p class="control">
              <button class="button is-danger is-light is-small" @click="showConfirm = true">{{ $t('reports.clear') }}</button>
            </p>
          </div>
          <div v-if="flash" class="notification is-success is-light flash fade-in">{{ flash }}</div>
        </template>
      </Toolbar>

      <div class="columns is-variable is-4">
        <div class="column is-4">
          <div class="card history-card fade-slide-up" style="--d:120ms">
            <header class="card-header">
              <p class="card-header-title">{{ $t('reports.history.title') }}</p>
              <button class="button is-small is-light card-header-icon" :aria-label="$t('common.refresh')" @click="refreshHistory">
                <span class="icon"><i class="mdi mdi-refresh" /></span>
              </button>
            </header>
            <div class="card-content">
              <transition-group name="fade-list" tag="ul" class="history-list">
                <li v-for="job in history" :key="job.id">
                  <button
                    type="button"
                    class="history-item"
                    :class="{ 'is-active': job.id === planId }"
                    @click="selectJob(job)"
                  >
                    <div class="history-main">
                      <div class="history-name">{{ formatHistoryTitle(job) }}</div>
                      <div class="history-id">{{ formatHistorySub(job) }}</div>
                    </div>
                    <div class="history-meta">
                      <span class="tag is-light" :class="statusClass(job.status)">{{ job.status }}</span>
                      <span class="history-run">{{ $t('reports.history.run_count') }}: {{ job.run_count }}</span>
                    </div>
                    <div class="history-times">
                      <span>{{ $t('reports.history.created') }}: {{ formatTs(job.created_utc) }}</span>
                      <span>{{ $t('reports.history.last_run') }}: {{ formatTs(job.last_run_utc) }}</span>
                    </div>
                  </button>
                </li>
              </transition-group>

              <div v-if="!history.length" class="history-empty">
                <span class="icon"><i class="mdi mdi-history" /></span>
                <span>{{ $t('reports.history.empty') }}</span>
              </div>
            </div>
          </div>
        </div>

        <div class="column is-8">
          <div class="columns">
            <div class="column is-7">
              <div class="box reports-card">
                <PassMatrix
                  v-if="matrix"
                  :matrix="matrix"
                  :col-count="matrixCols"
                  :row-labels="matrixRowLabels"
                  :row-hints="matrixTargets"
                  :col-labels="matrixPassLabels"
                />
                <div v-else class="has-text-centered has-text-grey">{{ $t('reports.matrix.empty') }}</div>
              </div>
            </div>
            <div class="column is-5">
              <CertificatePreview v-if="certMeta" :meta="certMeta" @refresh="refreshCert" />
              <article v-else class="message is-info is-small">
                <div class="message-body">{{ $t('reports.cert.no_cert') }}</div>
              </article>
            </div>
          </div>
        </div>
      </div>
    </div>

    <div v-if="showConfirm" class="modal is-active">
      <div class="modal-background" @click="showConfirm = false"></div>
      <div class="modal-card">
        <header class="modal-card-head">
          <p class="modal-card-title">{{ t('reports.clear.title') }}</p>
          <button class="delete" aria-label="close" @click="showConfirm = false"></button>
        </header>
        <section class="modal-card-body">
          <p>{{ t('reports.clear.confirm') }}</p>
        </section>
        <footer class="modal-card-foot">
          <button class="button" @click="showConfirm = false">{{ t('common.cancel') }}</button>
          <button class="button is-danger" :class="{ 'is-loading': deleting }" @click="confirmClearHistory">
            {{ t('reports.clear.confirm_cta') }}
          </button>
        </footer>
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">


import { ref, computed, onMounted } from 'vue';
import { useI18n } from 'vue-i18n';
import Toolbar from '@/components/common/Toolbar.vue';
import PassMatrix from '@/components/reports/PassMatrix.vue';
import CertificatePreview from '@/components/reports/CertificatePreview.vue';
import { useReportsStore } from '@/stores/reports';
import { useJobsStore } from '@/stores/jobs';
import { useToasts } from '@/composables/useToasts';
import type { JobSummary } from '@/services/ipc/types';

const { t } = useI18n();
const reports = useReportsStore();
const jobs = useJobsStore();
const toasts = useToasts();

const planId = ref('');
const exportDir = ref('');
const flash = ref<string|undefined>();
const showConfirm = ref(false);
const deleting = ref(false);
const model = computed(() => (planId.value ? reports.reportsByPlan[planId.value] : undefined));
const matrix = computed(() => (model.value?.summary?.matrix as string[][] | undefined));
const matrixCols = computed(() => (Array.isArray(matrix.value) ? Math.max(0, ...matrix.value.map(r => r.length)) : 0));
const matrixTargets = computed(() => (model.value?.summary?.targets as string[] | undefined) ?? []);
const matrixPassLabels = computed(() => (model.value?.summary?.pass_labels as string[] | undefined) ?? []);
const matrixRowLabels = computed(() => matrixTargets.value.map((p) => {
  const parts = p.split(/[/\\\\]/);
  return parts[parts.length - 1] || p;
}));
const certMeta = computed(() => (planId.value ? reports.certificatesByPlan[planId.value] : undefined));
const history = computed<JobSummary[]>(() => jobs.history ?? []);

async function load() {
  if (!planId.value) return;
  const res = await reports.loadReport(planId.value);
  if (!res) toasts.warning('errors.reports.load_failed', { planId: planId.value });
}
async function ensureExportDir(): Promise<string | null> {
  if (exportDir.value) return exportDir.value;
  await pickExportFolder();
  return exportDir.value || null;
}

async function exportPdf() {
  if (!planId.value) return;
  const dir = await ensureExportDir();
  if (!dir) return;
  try { await reports.exportReport(planId.value, 'pdf', dir); } catch {}
}
async function exportCsv() {
  if (!planId.value) return;
  const dir = await ensureExportDir();
  if (!dir) return;
  try { await reports.exportReport(planId.value, 'csv', dir); } catch {}
}
async function exportJson() {
  if (!planId.value) return;
  const dir = await ensureExportDir();
  if (!dir) return;
  try { await reports.exportReport(planId.value, 'json', dir); } catch {}
}
function refreshCert() {  }

async function pickExportFolder() {
  try {
    const dialog = (window as any)?.__TAURI__?.dialog;
    if (!dialog?.open) {
      toasts.error('errors.reports.export_folder_unavailable');
      return;
    }
    const picked = await dialog.open({ directory: true, multiple: false });
    if (typeof picked === 'string') {
      exportDir.value = picked;
    }
  } catch (e) {
    console.warn('[reports.export_folder.err]', e);
    toasts.error('errors.reports.export_folder_failed');
  }
}

async function refreshHistory() {
  try { await jobs.fetchHistory?.(200); } catch {}
}

async function confirmClearHistory() {
  if (deleting.value) return;
  deleting.value = true;
  try {
    const res = await jobs.clearHistory();
    planId.value = '';
    reports.reportsByPlan.value = {};
    reports.certificatesByPlan.value = {};
    flash.value = t('reports.clear.ok', { jobs: res.deleted_jobs, logs: res.deleted_logs });
    setTimeout(() => (flash.value = undefined), 2000);
  } finally {
    deleting.value = false;
    showConfirm.value = false;
  }
}

function selectJob(job: JobSummary) {
  planId.value = job.id;
}

function statusClass(status: string) {
  switch (status) {
    case 'SUCCESS': return 'is-success';
    case 'FAILED': return 'is-danger';
    case 'RUNNING': return 'is-warning';
    case 'PENDING': return 'is-info';
    case 'CANCELLED': return '';
    default: return '';
  }
}

function formatHistoryTitle(job: JobSummary) {
  try {
    const js = job.params_json ? JSON.parse(job.params_json) : null;
    const target = js?.targets?.[0]?.path;
    if (typeof target === 'string' && target) {
      const parts = target.split(/[/\\\\]/);
      return parts[parts.length - 1] || target;
    }
  } catch {}
  return job.name || job.id;
}

function formatHistorySub(job: JobSummary) {
  return job.id;
}

function formatTs(ts?: string | null) {
  if (!ts) return t('reports.history.never');
  const d = new Date(ts);
  return Number.isNaN(d.getTime()) ? ts : d.toLocaleString();
}

onMounted(() => { void refreshHistory(); });
import '@/styles/Reports.scss';
</script>

