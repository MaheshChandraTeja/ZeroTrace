<script setup lang="ts">
import { computed, onMounted, onScopeDispose, ref } from 'vue';
import { useRouter } from 'vue-router';
import { useI18n } from 'vue-i18n';
import ThemeToggle from '@/components/common/ThemeToggle.vue';
import JobSummaryCards from '@/components/dashboard/JobSummaryCards.vue';
import ThroughputChart from '@/components/dashboard/ThroughputChart.vue';
import ThermalsWidget from '@/components/dashboard/ThermalsWidget.vue';
import { useDevicesStore } from '@/stores/devices';
import { useLogsStore } from '@/stores/logs';
import { useJobsStore } from '@/stores/jobs';

import '@/styles/Dashboard.scss';

const router = useRouter();
const { t } = useI18n();
const devices = useDevicesStore();
const logs = useLogsStore();
const jobs = useJobsStore();

let tmr: ReturnType<typeof setInterval> | null = null;
let thrTimer: ReturnType<typeof setInterval> | null = null;
const throughputSamples = ref<Array<{ ts: string; mbps: number }>>([]);
let lastBytes = 0;
let lastTs = 0;

onMounted(() => {
  void devices.refresh();
  void logs.fetchRecent(50);
  void jobs.subscribeProgress();
  tmr = setInterval(() => {
    void devices.refresh();
    void logs.fetchRecent(50);
  }, 5000);
  thrTimer = setInterval(sampleThroughput, 1000);
});
onScopeDispose(() => {
  if (tmr) clearInterval(tmr);
  if (thrTimer) clearInterval(thrTimer);
});

const recentLogs = computed(() => (logs.entries ?? []).slice(0, 7));
const activeRuns = computed(() => Array.from(jobs.progress.values()).length);
const hasData    = computed(() => activeRuns.value + (recentLogs.value?.length ?? 0) > 0);

function goLogs()  { router.push({ name: 'logs'  }); }
function goErase() { router.push({ name: 'file-erase' }); }
function goJobs()  { router.push({ name: 'active-jobs'  }); }

function sampleThroughput() {
  const now = Date.now();
  const bytes = Array.from(jobs.progress.values()).reduce((sum, p) => sum + (p.bytes_done ?? 0), 0);
  if (lastTs) {
    const dt = Math.max(0.001, (now - lastTs) / 1000);
    let delta = bytes - lastBytes;
    if (delta < 0) delta = 0;
    const mbps = delta / dt / (1024 * 1024);
    throughputSamples.value.push({ ts: new Date(now).toISOString(), mbps });
    if (throughputSamples.value.length > 120) {
      throughputSamples.value.splice(0, throughputSamples.value.length - 120);
    }
  }
  lastTs = now;
  lastBytes = bytes;
}
</script>

<template>
  <section class="section dashboard">
    <!-- Header / toolbar -->
    <div class="container is-max-desktop">
      <div class="dashboard-hero">
        <div class="left">
          <h1 class="title is-3 fade-slide-up">{{ t('app.brand') }}</h1>
          <p class="subtitle is-6 has-text-muted fade-slide-up" style="--d:80ms">
            {{ t('dashboard.subtitle') }}
          </p>
        </div>
        <div class="right fade-slide-up" style="--d:120ms">
          <ThemeToggle />
        </div>
      </div>

      <div class="toolbar fade-slide-up" style="--d:160ms">
        <div class="buttons">
          <button class="button is-primary is-light ripple" @click="goErase">
            <span class="icon"><i class="mdi mdi-shield-lock-outline"/></span>
            <span>{{ t('dashboard.actions.new_erase') }}</span>
          </button>
          <button class="button is-link is-light ripple" @click="goJobs">
            <span class="icon"><i class="mdi mdi-progress-clock"/></span>
            <span>{{ t('dashboard.actions.active_jobs') }}</span>
          </button>
          <button class="button is-info is-light ripple" @click="goLogs">
            <span class="icon"><i class="mdi mdi-text-box-search-outline"/></span>
            <span>{{ t('dashboard.actions.logs') }}</span>
          </button>
        </div>
      </div>
    </div>

    <!-- Grid -->
    <div class="container is-max-widescreen">
      <div class="dashboard-grid">
        <!-- Summary cards -->
        <div v-if="activeRuns > 0" class="tile card-animate">
          <div class="card">
            <div class="card-content">
              <JobSummaryCards />
            </div>
          </div>
        </div>

        <!-- Throughput / Thermals -->
        <div class="tile card-animate">
          <div class="card">
            <header class="card-header">
              <p class="card-header-title">{{ t('dashboard.throughput.title') }}</p>
            </header>
            <div class="card-content">
              <ThroughputChart :samples="throughputSamples" />
            </div>
          </div>
        </div>

        <div class="tile card-animate">
          <div class="card">
            <header class="card-header">
              <p class="card-header-title">{{ t('dashboard.thermals.title') }}</p>
            </header>
            <div class="card-content">
              <ThermalsWidget />
            </div>
          </div>
        </div>

        <!-- Recent logs -->
        <div class="tile card-animate">
          <div class="card">
            <header class="card-header">
              <p class="card-header-title">{{ t('dashboard.logs.recent') }}</p>
              <a class="card-header-icon" @click="goLogs" :title="t('dashboard.logs.open')">
                <span class="icon"><i class="mdi mdi-open-in-new"/></span>
              </a>
            </header>
            <div class="card-content">
              <transition-group name="fade-list" tag="ul" class="log-list">
                <li v-for="(row, i) in recentLogs" :key="row.ts + i" class="log-row">
                  <span class="tag is-light" :class="{
                    'is-danger': row.level==='ERROR',
                    'is-warning': row.level==='WARN',
                    'is-info': row.level==='INFO',
                    'is-link': row.level==='DEBUG'
                  }">{{ row.level }}</span>
                  <span class="ts">{{ new Date(row.ts).toLocaleTimeString() }}</span>
                  <span class="msg">{{ row.message }}</span>
                </li>
              </transition-group>

              <!-- Skeleton when empty -->
              <ul v-if="!hasData" class="log-list">
                <li v-for="i in 5" :key="i" class="log-row skeleton">
                  <span class="tag is-light">&nbsp;</span>
                  <span class="ts">&nbsp;</span>
                  <span class="msg">&nbsp;</span>
                </li>
              </ul>
            </div>
          </div>
        </div>

      </div>
    </div>
  </section>
</template>

