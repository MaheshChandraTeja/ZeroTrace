

import { defineStore } from 'pinia';
import { ref } from 'vue';
import { useIpc } from '@/composables/useIpc';
import { useToasts } from '@/composables/useToasts';
import type { ReportModel, CertificateMeta } from '@/services/ipc/types';

export const useReportsStore = defineStore('reports', () => {
  const { call } = useIpc();
  const toasts = useToasts();

  const reportsByPlan = ref<Record<string, ReportModel>>({});
  const certificatesByPlan = ref<Record<string, CertificateMeta>>({});

  async function loadReport(planId: string): Promise<ReportModel | null> {
    try {
      const rep = await call('report_fetch', { planId });
      reportsByPlan.value[planId] = rep as unknown as ReportModel;
      return reportsByPlan.value[planId];
    } catch (e) {
      console.warn('[reports.load.err]', e);
      toasts.warning('errors.reports.load_failed', { planId });
      return null;
    }
  }

  async function exportReport(planId: string, kind: 'csv'|'json'|'pdf', destPath?: string): Promise<string> {
    try {
      if (!destPath || !destPath.trim()) {
        toasts.error('errors.reports.export_folder_required');
        throw new Error('missing export folder');
      }
      if (kind === 'csv') {
        const path = await call('export_job_csv', { jobId: planId, outPath: destPath });
        toasts.success('toast.reports.export_ok', { kind: 'csv' });
        return path;
      }
      if (kind === 'json') {
        const path = await call('export_job_json', { jobId: planId, outPath: destPath });
        toasts.success('toast.reports.export_ok', { kind: 'json' });
        return path;
      }
      const path = await call('generate_job_pdf', { jobId: planId, outPath: destPath });
      toasts.success('toast.reports.export_ok', { kind: 'pdf' });
      return path;
    } catch (e) {
      console.error('[reports.export.err]', e);
      toasts.error('errors.reports.export_failed', { kind });
      throw e;
    }
  }

  async function issueCertificate(jobId: string, runId: string, destPath: string): Promise<string> {
    try {
      const path = await call('generate_cert_pdf', { jobId, runId, outPath: destPath });
      certificatesByPlan.value[jobId] = { path, job_id: jobId, run_id: runId };
      toasts.success('toast.reports.certificate_ok');
      return path;
    } catch (e) {
      console.error('[reports.cert.err]', e);
      toasts.error('errors.reports.certificate_failed');
      throw e;
    }
  }

  return {
    reportsByPlan, certificatesByPlan,
    loadReport, exportReport, issueCertificate,
  };
});

