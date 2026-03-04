

export interface LogRow {
  id: number;
  ts_utc: string;
  level: 'TRACE'|'DEBUG'|'INFO'|'WARN'|'ERROR';
  message: string;
  ctx_json?: string | null;
  job_id?: string | null;
  run_id?: string | null;
  target?: string | null;
  file?: string | null;
  line?: number | null;
  span?: string | null;
}

type MsgIn =
  | { type: 'START'; cx: string }
  | { type: 'CHUNK'; cx: string; data: ArrayBuffer | string }
  | { type: 'END'; cx: string }
  | { type: 'ABORT'; cx: string };

type MsgOut =
  | { type: 'BATCH'; cx: string; rows: LogRow[] }
  | { type: 'ERROR'; cx: string; key: string; code: string }
  | { type: 'DONE'; cx: string; total: number };

const ctx: DedicatedWorkerGlobalScope = self as any;

let buffer = '';
let nextId = 1;
let total = 0;
let aborted = false;

function send(m: MsgOut) { ctx.postMessage(m); }

ctx.addEventListener('message', (ev: MessageEvent<MsgIn>) => {
  const m = ev.data;
  try {
    switch (m.type) {
      case 'START':
        buffer = '';
        nextId = 1;
        total = 0;
        aborted = false;
        return;
      case 'ABORT':
        aborted = true;
        buffer = '';
        return;
      case 'CHUNK':
        if (aborted) return;
        handleChunk(m.cx, m.data);
        return;
      case 'END':
        if (aborted) return;
        if (buffer.trim().length) {
          const rows = parseLines(buffer.split(/\r?\n/));
          total += rows.length;
          send({ type: 'BATCH', cx: m.cx, rows });
        }
        send({ type: 'DONE', cx: m.cx, total });
        buffer = '';
        return;
    }
  } catch (e) {
    send({ type: 'ERROR', cx: (m as any).cx ?? 'unknown', key: 'errors.worker.unexpected', code: String((e as any)?.message || e) });
  }
});

function handleChunk(cx: string, data: ArrayBuffer | string) {
  const text = typeof data === 'string' ? data : new TextDecoder('utf-8').decode(data);
  buffer += text;
  const lines = buffer.split(/\r?\n/);
  buffer = lines.pop() ?? '';
  const rows = parseLines(lines);
  if (rows.length) {
    total += rows.length;
    send({ type: 'BATCH', cx, rows });
  }
}

function parseLines(lines: string[]): LogRow[] {
  const out: LogRow[] = [];
  for (const line of lines) {
    if (!line) continue;
    const first = line.trim()[0];
    if (first === '{' || first === '[') {
      try {
        const obj = JSON.parse(line);
        if (Array.isArray(obj)) {
          for (const r of obj) out.push(normalizeJson(r));
        } else {
          out.push(normalizeJson(obj));
        }
        continue;
      } catch {
      }
    }
    const rx = /^\s*\[([^\]]+)]\s+([A-Z]+)\s+(.*?)(?:\s+\|\s+ctx=(\{.*\}))?\s*$/;
    const m = rx.exec(line);
    if (m) {
      const [, ts, levelRaw, msg, ctxJson] = m;
      out.push({
        id: nextId++,
        ts_utc: tryIso(ts),
        level: toLevel(levelRaw),
        message: msg,
        ctx_json: ctxJson ?? null,
      });
    } else {
      out.push({
        id: nextId++,
        ts_utc: new Date().toISOString(),
        level: 'INFO',
        message: line,
      });
    }
  }
  return out;
}

function normalizeJson(o: any): LogRow {
  return {
    id: nextId++,
    ts_utc: tryIso(o.ts || o.time || o.timestamp || new Date().toISOString()),
    level: toLevel(o.level || o.severity || 'INFO'),
    message: String(o.message ?? o.msg ?? ''),
    ctx_json: o.ctx ? safeJson(o.ctx) : o.context ? safeJson(o.context) : null,
    job_id: o.job_id ?? null,
    run_id: o.run_id ?? null,
    target: o.target ?? null,
    file: o.file ?? null,
    line: typeof o.line === 'number' ? o.line : null,
    span: o.span ?? null,
  };
}

function toLevel(s: string): LogRow['level'] {
  const x = String(s).toUpperCase();
  if (x === 'TRACE' || x === 'DEBUG' || x === 'INFO' || x === 'WARN' || x === 'ERROR') return x;
  return 'INFO';
}

function tryIso(s: string): string {
  const d = new Date(s);
  return isNaN(d.getTime()) ? new Date().toISOString() : d.toISOString();
}

function safeJson(v: unknown) {
  try { return JSON.stringify(v); } catch { return null; }
}

