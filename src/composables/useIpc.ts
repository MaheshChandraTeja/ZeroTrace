

import { ref, shallowRef } from 'vue';
import type { UnlistenFn } from '@tauri-apps/api/event';
import { nanoid } from 'nanoid';

import * as ipc from '@/services/ipc';
import type { IpcCommands, IpcEvents } from '@/services/ipc/types';
import { EVENTS } from '@/services/ipc/events';


export interface AppError extends Error {
  
  key: string;
  
  code: string;
  
  meta?: Record<string, unknown>;
  
  cause?: unknown;
  
  cx?: string;
}


function toAppError(e: unknown, fallbackKey = 'errors.unexpected', code = 'E_UNEXPECTED', cx?: string): AppError {
  const err = (e ?? {}) as any;
  const key = (err.key as string) || fallbackKey;
  const appErr: AppError = Object.assign(new Error(key), {
    name: 'AppError',
    key,
    code: (err.code as string) || code,
    meta: (err.meta as Record<string, unknown>) || undefined,
    cause: e,
    cx,
  });
  console.error('[ipc.err]', { code: appErr.code, key: appErr.key, cx: appErr.cx, meta: appErr.meta });
  return appErr;
}

type CommandName = keyof IpcCommands;
type CommandIn<C extends CommandName> = IpcCommands[C]['in'];
type CommandOut<C extends CommandName> = IpcCommands[C]['out'];

export function useIpc() {
  const busy = ref(false);
  const lastCx = ref<string | null>(null);
  const lastError = shallowRef<AppError | null>(null);

  
  async function call<C extends CommandName>(cmd: C, payload: CommandIn<C>, opts?: { timeoutMs?: number }): Promise<CommandOut<C>> {
    const cx = nanoid(10);
    busy.value = true;
    lastCx.value = cx;
    lastError.value = null;
    console.debug('[ipc.call]', { cmd, cx, hasPayload: !!payload, opts });

    try {
      const res = await ipc.invoke<CommandOut<C>>(cmd as string, payload, { cx, timeoutMs: opts?.timeoutMs });
      console.debug('[ipc.ok]', { cmd, cx });
      return res;
    } catch (e) {
      const err = toAppError(e, 'errors.ipc.invoke_failed', 'E_IPC_INVOKE', cx);
      lastError.value = err;
      throw err;
    } finally {
      busy.value = false;
    }
  }

  
  async function on<K extends keyof IpcEvents>(
    event: K,
    handler: (payload: IpcEvents[K]) => void | Promise<void>,
  ): Promise<UnlistenFn> {
    const cx = nanoid(8);
    console.debug('[ipc.on]', { event, cx });
    try {
      return await ipc.listen(event as string, async (data: IpcEvents[K]) => {
        try {
          await handler(data);
        } catch (e) {
          console.warn('[ipc.on.handler.err]', { event, cx, err: e });
        }
      });
    } catch (e) {
      const err = toAppError(e, 'errors.ipc.listen_failed', 'E_IPC_LISTEN', cx);
      lastError.value = err;
      throw err;
    }
  }

  
  async function once<K extends keyof IpcEvents>(
    event: K,
    handler: (payload: IpcEvents[K]) => void | Promise<void>,
  ): Promise<void> {
    const un = await on(event, async (p) => {
      try {
        await handler(p);
      } finally {
        un();
      }
    });
  }

  return {
    busy,
    lastCx,
    lastError,
    call,
    on,
    once,
    EVENTS,
  };
}

