

import { defineStore } from 'pinia';
import { computed, reactive, ref, onScopeDispose, getCurrentScope } from 'vue';
import type {
  ErasePlan, EraseTarget, JobProgress, JobSummary, VerifyMode,
} from '@/services/ipc/types';
import { useIpc } from '@/composables/useIpc';
import { useToasts } from '@/composables/useToasts';
import { nanoid } from 'nanoid';

type RunKey = `${string}:${string}`;

export const useJobsStore = defineStore('jobs', () => {
  const { call, on } = useIpc();
  const toasts = useToasts();

  const activePlan = ref<ErasePlan | null>(null);
  const status = ref<'IDLE'|'RUNNING'|'PAUSED'|'FAILED'|'DONE'>('IDLE');
  const history = ref<JobSummary[]>([]);
  const progress = reactive(new Map<RunKey, JobProgress>());
  let unsubs: Array<() => void> = [];

  const overallPct = computed(() => {
    const vals = Array.from(progress.values());
    if (vals.length === 0) return 0;
    const sum = vals.reduce((acc, p) => acc + (p.percent ?? (p.bytes_total ? (p.bytes_done / p.bytes_total) * 100 : 0)), 0);
    return Math.max(0, Math.min(100, sum / vals.length));
  });
  const isBusy = computed(() => status.value === 'RUNNING');

  async function scanPath(path: string | string[]): Promise<EraseTarget[]> {
    console.debug('[jobs.scan.req]', { count: Array.isArray(path) ? path.length : 1 });
    try {
      const res = await call('scan_path', { paths: Array.isArray(path) ? path : [path] });
      console.debug('[jobs.scan.ok]', { count: res.length });
      return res;
    } catch (e) {
      console.error('[jobs.scan.err]', e);
      toasts.error('errors.jobs.scan_failed');
      throw e;
    }
  }

  async function createPlan(input: Partial<ErasePlan>): Promise<ErasePlan> {
    console.debug('[jobs.plan.create.req]');
    try {
      const plan: ErasePlan = {
        id: input.id ?? `plan_${nanoid(8)}`,
        targets: input.targets ?? [],
        passes: input.passes ?? [],
        chunk_size: input.chunk_size ?? 4 * 1024 * 1024,
      };
      activePlan.value = plan;
      console.debug('[jobs.plan.create.ok]', { id: plan.id, targets: plan.targets.length, passes: plan.passes.length });
      toasts.success('toast.jobs.plan_created', { id: plan.id });
      return plan;
    } catch (e) {
      console.error('[jobs.plan.create.err]', e);
      toasts.error('errors.jobs.plan_create_failed');
      throw e;
    }
  }

  async function start(jobId?: string): Promise<{ runId: string }> {
    if (!activePlan.value) {
      toasts.warning('errors.jobs.missing_plan');
      throw new Error('errors.jobs.missing_plan');
    }
    const id = jobId ?? activePlan.value.id ?? `job_${nanoid(6)}`;
    console.debug('[jobs.start.req]', { jobId: id });
    try {
      const runId = await call('job_start', { jobId: id, plan: activePlan.value });
      status.value = 'RUNNING';
      toasts.info('toast.jobs.started', { jobId: id });
      return { runId };
    } catch (e) {
      status.value = 'FAILED';
      console.error('[jobs.start.err]', e);
      toasts.error('errors.jobs.start_failed');
      throw e;
    }
  }

  async function fetchHistory(limit = 100): Promise<JobSummary[]> {
    console.debug('[jobs.history.req]', { limit });
    try {
      const rows = await call('jobs_recent', { limit });
      history.value = rows;
      console.debug('[jobs.history.ok]', { count: rows.length });
      return rows;
    } catch (e) {
      console.error('[jobs.history.err]', e);
      toasts.error('errors.reports.history_failed');
      throw e;
    }
  }

  async function clearHistory(): Promise<{ deleted_logs: number; deleted_jobs: number }> {
    console.debug('[jobs.history.clear.req]');
    try {
      const res = await call('jobs_clear_history', {});
      history.value = [];
      console.debug('[jobs.history.clear.ok]', res);
      return { deleted_logs: res?.deleted_logs ?? 0, deleted_jobs: res?.deleted_jobs ?? 0 };
    } catch (e) {
      console.error('[jobs.history.clear.err]', e);
      toasts.error('errors.reports.clear_failed');
      throw e;
    }
  }

  
  async function subscribeProgress(): Promise<void> {
    if (unsubs.length) return;

    unsubs.push(await on('EVENT_PROGRESS', (p: JobProgress) => {
      const key = `${p.job_id}:${p.run_id}` as RunKey;
      progress.set(key, p);
    }));

    unsubs.push(await on('EVENT_JOB_STATUS', (s: { job_id: string; run_id: string; status: string }) => {
      if (s.status === 'SUCCESS' || s.status === 'FAILED' || s.status === 'CANCELLED') {
        progress.delete(`${s.job_id}:${s.run_id}` as RunKey);
        status.value = s.status === 'SUCCESS' ? 'DONE' : 'FAILED';
      }
    }));
  }

  async function verify(mode: VerifyMode, expectPattern?: string): Promise<unknown> {
    if (!activePlan.value) {
      toasts.warning('errors.jobs.missing_plan');
      throw new Error('errors.jobs.missing_plan');
    }
    const targets = activePlan.value.targets;
    console.debug('[jobs.verify.req]', { mode, targets: targets.length });
    try {
      let res: unknown;
      if (mode.kind === 'FULL') {
        res = await call('verify_full_cmd', { targets, expect: expectPattern ?? null });
      } else {
        res = await call('verify_sample_cmd', {
          targets,
          count: mode.count ?? 64,
          sampleLen: mode.sampleLen ?? 4096,
        });
      }
      console.debug('[jobs.verify.ok]');
      toasts.success('toast.jobs.verify_ok');
      return res;
    } catch (e) {
      console.error('[jobs.verify.err]', e);
      toasts.error('errors.jobs.verify_failed');
      throw e;
    }
  }

  function reset() {
    activePlan.value = null;
    status.value = 'IDLE';
    progress.clear();
  }

  function unsubscribe() {
    unsubs.forEach(u => u());
    unsubs = [];
  }

  if (getCurrentScope()) onScopeDispose(unsubscribe);

  return {
    activePlan, history, status, progress,
    overallPct, isBusy,
    scanPath, createPlan, start, fetchHistory, clearHistory, subscribeProgress, verify, reset, unsubscribe,
  };
});

