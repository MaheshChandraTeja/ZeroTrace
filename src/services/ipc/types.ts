




export interface Device {
  id: string;
  model?: string;
  serial?: string;
  size_bytes?: number;
  kind?: 'SSD' | 'NVMe' | 'HDD' | 'Unknown';
  interface?: 'SATA' | 'NVMe' | 'USB' | 'SAS' | 'Unknown';
  temp_c?: number | null;
  health?: 'OK' | 'WARN' | 'FAIL' | 'Unknown';
}


export interface EraseTarget {
  id?: string;
  kind: 'DEVICE' | 'FILE' | 'FOLDER';
  path: string;
  len?: number;
}


export type PassPattern =
  | { kind: 'ZERO' }
  | { kind: 'ONES' }
  | { kind: 'RANDOM' }
  | { kind: 'BYTE'; value: number };


export interface ErasePass {
  pattern: PassPattern;
  verify_after?: boolean;
}


export interface ErasePlan {
  id?: string;
  job_id?: string;
  name?: string;
  targets: EraseTarget[];
  passes: ErasePass[];
  chunk_size?: number;
  delete_after?: boolean;
  verify_sample?: { count: number; sample_len: number };
}


export interface JobProgress {
  job_id: string;
  run_id: string;
  phase: 'WRITE' | 'VERIFY' | 'IDLE';
  percent: number;
  bytes_done: number;
  bytes_total: number;
  pass_index?: number;
  message?: string;
}


export interface JobFinished {
  job_id: string;
  run_id: string;
  status: 'SUCCESS' | 'FAILED' | 'CANCELLED';
}


export interface JobError {
  job_id: string;
  run_id?: string | null;
  message: string;
}


export interface JobSummary {
  id: string;
  name: string;
  status: string;
  created_utc: string;
  last_run_utc?: string | null;
  run_count: number;
  params_json?: string;
  stats_json?: string;
}


export interface LogRow {
  id: number;
  ts_utc: string;
  level: 'TRACE' | 'DEBUG' | 'INFO' | 'WARN' | 'ERROR';
  message: string;
  ctx_json?: string | null;
  job_id?: string | null;
  run_id?: string | null;
  target?: string | null;
  file?: string | null;
  line?: number | null;
  span?: string | null;
}


export interface VerifyReport {
  ok: boolean;
  details?: Record<string, unknown>;
}


export type VerifyMode =
  | { kind: 'SAMPLE'; count: number; sampleLen: number }
  | { kind: 'FULL' };


export interface ReportModel {
  plan_id: string;
  summary: Record<string, unknown>;
}

export interface CertificateMeta {
  path: string;
  job_id: string;
  run_id: string;
}


export interface ScheduleItem {
  id: string;
  cron: string;
  job_id: string;
  enabled: boolean;
  created_utc: string;
  last_tick_utc?: string | null;
}


export interface AdaptiveProfile {
  id: string;
  label: string;
  engine_profile: string;
  options: Record<string, unknown>;
  features: string[];
}

export interface SettingsPayload {
  profiles: AdaptiveProfile[];
  complianceTargets: string[];
  ui: { theme: 'dark' | 'light'; compact: boolean };
  safety: { requireHoldToConfirm: boolean; safeListPaths: string[] };
}


export interface ThermalSample {
  deviceId: string;
  tempC?: number;
  flags?: string[];
  ts?: number;
}

export interface PowerSample {
  onAc?: boolean;
  batteryPct?: number;
  ts?: number;
}




export interface IpcCommands {
  devices_list: {
    in: Record<string, never>;
    out: Device[];
  };

  job_start: {
    in: { jobId: string; plan: ErasePlan };
    out: string;
  };

  export_job_csv: {
    in: { jobId: string; outPath: string };
    out: string;
  };

  export_job_json: {
    in: { jobId: string; outPath: string };
    out: string;
  };

  generate_job_pdf: {
    in: { jobId: string; outPath: string };
    out: string;
  };

  generate_cert_pdf: {
    in: { jobId: string; runId: string; outPath: string };
    out: string;
  };

  verify_sample_cmd: {
    in: { targets: EraseTarget[]; count: number; sampleLen: number };
    out: VerifyReport;
  };

  verify_full_cmd: {
    in: { targets: EraseTarget[]; expect: string | null };
    out: VerifyReport;
  };

  plan_save: {
    in: { jobId: string; name?: string; plan: ErasePlan };
    out: void;
  };
  schedules_fetch: {
    in: Record<string, never>;
    out: ScheduleItem[];
  };
  schedules_add: {
    in: { item: { cron: string; job_id: string; enabled?: boolean } };
    out: ScheduleItem;
  };
  schedules_toggle: {
    in: { id: string; enabled: boolean };
    out: void;
  };
  schedules_remove: {
    in: { id: string };
    out: void;
  };

  logs_recent: {
    in: { jobId?: string | null; limit?: number };
    out: LogRow[];
  };
  logs_clear: {
    in: Record<string, never>;
    out: { deleted: number; deleted_files: number };
  };

  jobs_recent: {
    in: { limit?: number };
    out: JobSummary[];
  };
  jobs_clear_history: {
    in: Record<string, never>;
    out: { deleted_logs: number; deleted_jobs: number };
  };

  scheduler_enqueue_cmd: {
    in: { jobId: string };
    out: void;
  };

  scan_path: {
    in: { paths: string[] };
    out: EraseTarget[];
  };

  settings_defaults: {
    in: Record<string, never>;
    out: SettingsPayload;
  };

  settings_save: {
    in: SettingsPayload;
    out: void;
  };

  schedules_fetch: {
    in: Record<string, never>;
    out: ScheduleItem[];
  };

  schedules_add: {
    in: { item: Omit<ScheduleItem, 'id' | 'last_tick_utc'> };
    out: ScheduleItem;
  };

  schedules_toggle: {
    in: { id: string; enabled: boolean };
    out: void;
  };

  schedules_remove: {
    in: { id: string };
    out: void;
  };

  report_fetch: {
    in: { planId: string };
    out: ReportModel;
  };

  smartctl_status: {
    in: Record<string, never>;
    out: { found: boolean; path?: string };
  };
  smartctl_set_path: {
    in: { path: string };
    out: void;
  };
}




export interface IpcEvents {
  EVENT_PROGRESS: JobProgress;
  EVENT_JOB_STATUS: JobFinished | JobError;
  EVENT_LOG: LogRow;
  EVENT_THERMALS: ThermalSample | ThermalSample[];
  EVENT_POWER: PowerSample;
}


