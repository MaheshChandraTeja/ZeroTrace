

import { invoke as tauriInvoke } from '@tauri-apps/api/core';
import { listen as tauriListen, type UnlistenFn, type Event } from '@tauri-apps/api/event';
import { nanoid } from 'nanoid';
import type { IpcCommands, IpcEvents } from './types';
import { EVENTS, RAW } from './events';



export class IpcError extends Error {
  key: string;
  code: string;
  meta?: Record<string, unknown>;
  cx?: string;
  constructor(key: string, code: string, meta?: Record<string, unknown>, cx?: string, cause?: unknown) {
    super(key);
    this.name = 'IpcError';
    this.key = key;
    this.code = code;
    this.meta = meta;
    this.cx = cx;
    (this as any).cause = cause;
  }
}

function isTransient(err: unknown): boolean {
  const m = String((err as any)?.message ?? (err as any));
  return /(EAGAIN|ETIMEDOUT|EAI_AGAIN|timeout|Transient|Resource busy|EBUSY|Database is locked)/i.test(m);
}



export async function invoke<T>(
  cmd: string,
  payload?: object,
  opts?: { cx?: string; timeoutMs?: number; retries?: number },
): Promise<T> {
  const cx = opts?.cx ?? nanoid(10);
  const timeoutMs = Math.max(5000, opts?.timeoutMs ?? 15000);
  let retries = Math.max(0, opts?.retries ?? 2);

  const body = Object.assign({}, payload ?? {}, { _cx: cx });

  console.debug('[ipc.invoke.req]', { cmd, cx, hasPayload: !!payload, timeoutMs, retries });

  const attempt = async (): Promise<T> => {
    const t = new Promise<never>((_, rej) => setTimeout(() => rej(new Error('TIMEOUT')), timeoutMs));
    return (await Promise.race([tauriInvoke<T>(cmd, body), t])) as T;
  };

  while (true) {
    try {
      const res = await attempt();
      console.debug('[ipc.invoke.ok]', { cmd, cx });
      return res;
    } catch (e) {
      if (retries > 0 && isTransient(e)) {
        const backoff = 300 + Math.random() * 500;
        console.warn('[ipc.invoke.retry]', { cmd, cx, retries, backoff });
        await new Promise((r) => setTimeout(r, backoff));
        retries -= 1;
        continue;
      }
      console.error('[ipc.invoke.err]', { cmd, cx, err: String((e as any)?.message ?? e) });
      throw new IpcError('errors.ipc.invoke_failed', 'E_IPC_INVOKE', { cmd }, cx, e);
    }
  }
}




export async function listen<K extends keyof IpcEvents>(
  event: K | string,
  handler: (payload: IpcEvents[K]) => void | Promise<void>,
): Promise<UnlistenFn> {
  switch (event) {
    case EVENTS.PROGRESS: {
      return tauriListen(RAW.JOB_PROGRESS, (e: Event<IpcEvents[typeof EVENTS.PROGRESS]>) => handler(e.payload));
    }
    case EVENTS.JOB_STATUS: {
      const unsubs: UnlistenFn[] = [];
      const u1 = await tauriListen(RAW.JOB_FINISHED, (e: Event<any>) => handler(e.payload));
      const u2 = await tauriListen(RAW.JOB_ERROR, (e: Event<any>) => handler(e.payload));
      unsubs.push(u1, u2);
      return () => unsubs.forEach((u) => u());
    }
    case EVENTS.LOG: {
      return tauriListen(RAW.LOG, (e: Event<any>) => handler(e.payload));
    }
    case EVENTS.THERMALS: {
      return tauriListen(RAW.THERMALS, (e: Event<any>) => handler(e.payload));
    }
    case EVENTS.POWER: {
      return tauriListen(RAW.POWER, (e: Event<any>) => handler(e.payload));
    }
    default: {
      console.warn('[ipc.listen.pass-through]', { event });
      return tauriListen(event as string, (e: Event<any>) => handler(e.payload));
    }
  }
}

