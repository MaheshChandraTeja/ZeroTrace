
export const EVENTS = {
  PROGRESS: 'EVENT_PROGRESS',
  JOB_STATUS: 'EVENT_JOB_STATUS',
  LOG: 'EVENT_LOG',
  THERMALS: 'EVENT_THERMALS',
  POWER: 'EVENT_POWER',
} as const;

export type EventKey = typeof EVENTS[keyof typeof EVENTS];


export const RAW = {
  JOB_PROGRESS: 'job-progress',
  JOB_FINISHED: 'job-finished',
  JOB_ERROR: 'job-error',
  LOG: 'audit-log',
  THERMALS: 'device-thermals',
  POWER: 'power-state',
} as const;

