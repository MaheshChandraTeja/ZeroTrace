

import { appDataDir, join } from '@tauri-apps/api/path';
import { exists, mkdir } from '@tauri-apps/plugin-fs';

const SUBDIR = (import.meta.env.VITE_DATA_SUBDIR as string) || 'ZeroTrace';
const DIRS = {
  root: '',
  db: 'db',
  logs: 'logs',
  exports: 'exports',
  reports: 'reports',
  certs: 'certs',
  cache: 'cache',
  tmp: 'tmp',
} as const;

async function ensureDir(path: string) {
  if (!(await exists(path))) {
    await mkdir(path, { recursive: true });
  }
}


export async function getAppDataRoot(): Promise<string> {
  const base = await appDataDir();
  const root = await join(base, SUBDIR);
  await ensureDir(root);
  return root;
}


export async function getDir(kind: keyof Omit<typeof DIRS, 'root'>): Promise<string> {
  const root = await getAppDataRoot();
  const full = await join(root, DIRS[kind]);
  await ensureDir(full);
  return full;
}


export async function paths() {
  const root = await getAppDataRoot();
  const [db, logs, exportsDir, reports, certs, cache, tmp] = await Promise.all([
    getDir('db'), getDir('logs'), getDir('exports'), getDir('reports'),
    getDir('certs'), getDir('cache'), getDir('tmp'),
  ]);
  return { root, db, logs, exports: exportsDir, reports, certs, cache, tmp };
}


export async function debugPrintPaths() {
  const p = await paths();
  console.debug('[paths]', p);
}

