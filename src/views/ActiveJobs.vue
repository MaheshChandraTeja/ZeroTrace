<template>
  <section class="section active-jobs">
    <div class="container is-max-widescreen">
      <div class="jobs-header">
        <div>
          <h2 class="title is-4">{{ $t('active_jobs.title') }}</h2>
          <p class="subtitle is-6 has-text-muted">{{ $t('active_jobs.subtitle') }}</p>
        </div>
        <button class="button is-light" @click="refresh">
          <span class="icon"><i class="mdi mdi-refresh"/></span>
          <span>{{ $t('common.refresh') }}</span>
        </button>
      </div>

      <div class="card jobs-card">
        <header class="card-header">
          <p class="card-header-title">{{ $t('active_jobs.in_progress') }}</p>
        </header>
        <div class="card-content">
          <div v-if="runs.length === 0" class="empty">
            <span class="icon"><i class="mdi mdi-progress-alert"/></span>
            <span>{{ $t('active_jobs.empty') }}</span>
          </div>

          <div v-for="p in runs" :key="runKey(p)" class="job-row">
            <div class="job-main">
              <div class="job-id">
                <span class="label">{{ $t('active_jobs.job') }}</span>
                <code>{{ p.job_id }}</code>
              </div>
              <div class="job-id">
                <span class="label">{{ $t('active_jobs.run') }}</span>
                <code>{{ p.run_id }}</code>
              </div>
              <span class="tag is-light" :class="phaseClass(p.phase)">{{ p.phase }}</span>
            </div>
            <progress class="progress is-primary" :value="clamped(p.percent)" max="100" />
            <div class="job-meta">
              <span>{{ prettyBytes(p.bytes_done) }} / {{ prettyBytes(p.bytes_total) }}</span>
              <span class="has-text-muted">{{ p.message }}</span>
            </div>
          </div>
        </div>
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed, onMounted } from 'vue';
import { useJobsStore } from '@/stores/jobs';
import type { JobProgress } from '@/services/ipc/types';
import '@/styles/ActiveJobs.scss';

const jobs = useJobsStore();

const runs = computed<JobProgress[]>(() => Array.from(jobs.progress.values()));
const runKey = (p: JobProgress) => `${p.job_id}:${p.run_id}`;

function clamped(p: number | undefined) {
  const v = typeof p === 'number' ? p : 0;
  return Math.max(0, Math.min(100, v));
}

function prettyBytes(n?: number) {
  const v = typeof n === 'number' ? n : 0;
  const u = ['B','KB','MB','GB','TB']; let i = 0; let x = v;
  while (x >= 1024 && i < u.length - 1) { x /= 1024; i++; }
  return `${x.toFixed(1)} ${u[i]}`;
}

function phaseClass(p?: string) {
  if (p === 'VERIFY') return 'is-info';
  if (p === 'WRITE') return 'is-primary';
  return 'is-light';
}

function refresh() {
  void jobs.subscribeProgress();
}

onMounted(() => { void jobs.subscribeProgress(); });
</script>

