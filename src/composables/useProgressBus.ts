

import { computed, readonly, shallowReactive, shallowRef } from 'vue';
import { useIpc } from './useIpc';
import type { JobProgress } from '@/services/ipc/types';

type RunKey = `${string}:${string}`;


function keyOf(p: JobProgress): RunKey {
  return `${p.job_id}:${p.run_id}`;
}

export function useProgressBus() {
  const { on, EVENTS } = useIpc();

  const byRun = shallowReactive(new Map<RunKey, JobProgress>());
  const lastFrame = shallowRef<number | null>(null);
  const rafPending = shallowRef(false);

  
  function scheduleRaf() {
    if (rafPending.value) return;
    rafPending.value = true;
    lastFrame.value = requestAnimationFrame(() => {
      rafPending.value = false;
    });
  }

  
  async function start(): Promise<() => void> {
    const unsubs: Array<() => void> = [];

    const unProgress = await on('EVENT_PROGRESS', (p: JobProgress) => {
      byRun.set(keyOf(p), p);
      scheduleRaf();
    });
    unsubs.push(unProgress);

    const unStatus = await on('EVENT_JOB_STATUS', (s: { job_id: string; run_id: string; status: string }) => {
      if (s.status === 'SUCCESS' || s.status === 'FAILED' || s.status === 'CANCELLED') {
        byRun.delete(`${s.job_id}:${s.run_id}`);
        scheduleRaf();
      }
    });
    unsubs.push(unStatus);

    return () => unsubs.forEach((u) => u());
  }

  
  const overallPercent = computed(() => {
    const vals = Array.from(byRun.values());
    if (vals.length === 0) return 0;
    let sum = 0;
    for (const p of vals) {
      const pct = Math.max(0, Math.min(100, p.percent ?? (p.bytes_total ? (p.bytes_done / p.bytes_total) * 100 : 0)));
      sum += pct;
    }
    return sum / vals.length;
  });

  
  const runs = computed(() => Array.from(byRun.values()).sort((a, b) => keyOf(a).localeCompare(keyOf(b))));

  
  function drop(jobId: string, runId: string) {
    byRun.delete(`${jobId}:${runId}`);
    scheduleRaf();
  }

  
  function reset() {
    byRun.clear();
    scheduleRaf();
  }

  return {
    start,
    byRun: readonly(byRun),
    runs,
    overallPercent,
    drop,
    reset,
  };
}

