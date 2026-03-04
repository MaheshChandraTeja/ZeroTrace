

import { onMounted, onBeforeUnmount, ref } from 'vue';
import { listen, type EventCallback, type UnlistenFn } from '@tauri-apps/api/event';

const EVT_DROP = 'tauri://file-drop';
const EVT_HOVER = 'tauri://file-drop-hover';
const EVT_CANCEL = 'tauri://file-drop-cancelled';

export interface DragDropOptions {
  
  safeList?: string[];
  
  confirm?: (i18nKey: string, meta?: Record<string, unknown>) => Promise<boolean>;
  
  confirmKey?: string;
  
  maxItems?: number;
}

export interface DragDropResult {
  paths: string[];
}

export function useDragDrop(opts: DragDropOptions, onResult: (r: DragDropResult) => void) {
  const hovering = ref(false);
  const nativeActive = ref(false);
  const unsubs: UnlistenFn[] = [];

  
  function log(evt: string, meta?: unknown) {
    console.debug('[dnd]', evt, meta ?? {});
  }

  
  function filterPaths(paths: string[]): string[] {
    const uniq = Array.from(new Set(paths.map((p) => p.trim()).filter(Boolean)));
    if (opts.maxItems && uniq.length > opts.maxItems) {
      return uniq.slice(0, opts.maxItems);
    }
    if (!opts.safeList || opts.safeList.length === 0) return uniq;
    return uniq.filter((p) => opts.safeList!.some((prefix) => p.startsWith(prefix)));
  }

  async function handleDrop(paths: string[]) {
    const filtered = filterPaths(paths);
    if (filtered.length === 0) {
      log('drop.filtered_empty', { count: paths.length });
      return;
    }
    if (opts.confirm) {
      const ok = await opts.confirm(opts.confirmKey ?? 'confirm.drop', { count: filtered.length });
      if (!ok) {
        log('drop.confirm_reject', { count: filtered.length });
        return;
      }
    }
    log('drop.ok', { count: filtered.length });
    onResult({ paths: filtered });
  }

  
  async function enableTauri() {
    try {
      const onHover: EventCallback<string[]> = (e) => {
        hovering.value = true;
        log('hover', { count: (e?.payload ?? []).length });
      };
      const onCancel: EventCallback<null> = () => {
        hovering.value = false;
        log('cancel');
      };
      const onDropEvt: EventCallback<string[]> = (e) => {
        hovering.value = false;
        const list = Array.isArray(e?.payload) ? (e.payload as string[]) : [];
        void handleDrop(list);
      };

      unsubs.push(await listen(EVT_HOVER, onHover));
      unsubs.push(await listen(EVT_CANCEL, onCancel));
      unsubs.push(await listen(EVT_DROP, onDropEvt));
      nativeActive.value = true;
    } catch (e) {
      nativeActive.value = false;
      log('tauri_listen_denied', e);
    }
  }

  
  function enableDom(node: HTMLElement) {
    node.addEventListener('dragover', (ev) => {
      ev.preventDefault();
      hovering.value = true;
    });
    node.addEventListener('dragleave', () => {
      hovering.value = false;
    });
    node.addEventListener('drop', (ev) => {
      ev.preventDefault();
      hovering.value = false;
      const files = Array.from(ev.dataTransfer?.files ?? []);
      const paths = files
        .map((f) => {
          const anyF: any = f;
          return anyF?.path || anyF?.webkitRelativePath || f.name;
        })
        .map((p) => String(p).trim())
        .filter(Boolean);
      const filtered = filterPaths(paths);
      if (filtered.length > 0) {
        log('drop.dom_files.accepted', { count: filtered.length });
        void handleDrop(filtered);
      } else {
        log('drop.dom_files', { count: paths.length });
      }
    });
  }

  onMounted(() => {
    void enableTauri();
  });

  onBeforeUnmount(() => {
    hovering.value = false;
    unsubs.forEach((u) => u());
    unsubs.length = 0;
  });

  return {
    hovering,
    nativeActive,
    
    bindFallback(el: HTMLElement | null) {
      if (el) enableDom(el);
    },
  };
}

