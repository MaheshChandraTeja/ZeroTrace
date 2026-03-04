<template>
  <section class="columns is-multiline is-variable is-3">
    <div
      v-for="run in runs"
      :key="runKey(run)"
      class="column is-one-third-desktop is-half-tablet"
    >
      <div class="card">
        <header class="card-header">
          <p class="card-header-title">
            <!-- job id shown as machine id; display text from i18n outside -->
            {{ $t('dashboard.jobs.card_title') }}
          </p>
          <span class="tag is-info is-light mr-3">{{ run.phase }}</span>
        </header>

        <div class="card-content">
          <div class="content">
            <progress
              class="progress is-primary"
              :value="clamped(run.percent)"
              max="100"
              :aria-label="$t('dashboard.jobs.progress_aria')"
            />
            <div class="job-meta-grid">
              <div class="meta-item">
                <span class="meta-label">{{ $t('dashboard.jobs.job_id') }}</span>
                <code class="meta-value">{{ run.job_id }}</code>
              </div>
              <div class="meta-item">
                <span class="meta-label">{{ $t('dashboard.jobs.run_id') }}</span>
                <code class="meta-value">{{ run.run_id }}</code>
              </div>
              <div class="meta-item">
                <span class="meta-label">{{ $t('dashboard.jobs.pass') }}</span>
                <span class="meta-value meta-text">{{ (run.pass_index ?? 0) + 1 }}</span>
              </div>
              <div class="meta-item meta-bytes">
                <span class="meta-label">{{ $t('dashboard.jobs.bytes') }}</span>
                <code class="meta-value">{{ prettyBytes(run.bytes_done) }} / {{ prettyBytes(run.bytes_total) }}</code>
              </div>
            </div>
          </div>
        </div>

        <footer class="card-footer">
          <a class="card-footer-item" @click.prevent="openLogs(run)">
            {{ $t('dashboard.jobs.open_logs') }}
          </a>
          <a class="card-footer-item" @click.prevent="dismiss(run)">
            {{ $t('common.dismiss') }}
          </a>
        </footer>
      </div>
    </div>

  </section>
</template>

<script setup lang="ts">


import { computed } from 'vue';
import type { JobProgress } from '@/services/ipc/types';
import { useJobsStore } from '@/stores/jobs';
import { useToasts } from '@/composables/useToasts';

const jobs = useJobsStore();
const toasts = useToasts();

const runs = computed<JobProgress[]>(() => Array.from(jobs.progress.values()));
const runKey = (p: JobProgress) => `${p.job_id}:${p.run_id}`;

function clamped(p: number | undefined) {
  const v = typeof p === 'number' ? p : 0;
  return Math.max(0, Math.min(100, v));
}

function prettyBytes(n: number | undefined) {
  const v = typeof n === 'number' ? n : 0;
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let u = 0; let x = v;
  while (x >= 1024 && u < units.length - 1) { x /= 1024; u++; }
  return `${x.toFixed(1)} ${units[u]}`;
}

function openLogs(p: JobProgress) {
  console.debug('[ui.job.open_logs]', { job_id: p.job_id, run_id: p.run_id });
  toasts.info('dashboard.jobs.open_logs_clicked', { job_id: p.job_id });
}

function dismiss(p: JobProgress) {
  console.debug('[ui.job.dismiss]', { key: runKey(p) });
  jobs.progress.delete(runKey(p) as any);
}
</script>

<style scoped>
.card-footer-item { cursor: pointer; }
</style>

