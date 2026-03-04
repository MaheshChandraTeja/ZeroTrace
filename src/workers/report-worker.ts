

export type ReportInput = {
  passes: Array<{ pattern: { kind: string }; verify_after?: boolean }>;
  records: Array<{
    target: string;
    passIndex: number;
    block: number;
    status: 'OK' | 'FAIL' | 'SKIP';
    bytes?: number;
    mbps?: number;
    ts?: number;
  }>;
};

export type ReportOutput = {
  passMix: Array<{ x: string; y: number }>;
  statusHistogram: Record<'OK'|'FAIL'|'SKIP', number>;
  matrix: string[][];
  throughput: Array<{ ts: number; mbps: number }>;
  summary: Record<string, unknown>;
};

type MsgIn =
  | { type: 'INIT'; cx?: string }
  | { type: 'PROCESS'; cx: string; payload: ReportInput }
  | { type: 'ABORT'; cx: string };

type MsgOut =
  | { type: 'PROGRESS'; cx: string; pct: number; note?: string }
  | { type: 'RESULT'; cx: string; result: ReportOutput }
  | { type: 'ERROR'; cx: string; key: string; code: string; meta?: any };

const ctx: DedicatedWorkerGlobalScope = self as any;
let aborted = false;

function send(m: MsgOut) { ctx.postMessage(m); }

function err(cx: string, key: string, code: string, meta?: any): never {
  send({ type: 'ERROR', cx, key, code, meta });
  throw new Error(code);
}

ctx.addEventListener('message', (ev: MessageEvent<MsgIn>) => {
  const m = ev.data;
  try {
    if (m.type === 'INIT') {
      aborted = false;
      send({ type: 'PROGRESS', cx: m.cx ?? 'init', pct: 0, note: 'worker.init' });
      return;
    }
    if (m.type === 'ABORT') {
      aborted = true;
      send({ type: 'PROGRESS', cx: m.cx, pct: 0, note: 'worker.aborted' });
      return;
    }
    if (m.type === 'PROCESS') {
      aborted = false;
      processReport(m.cx, m.payload).catch(e => {
        send({ type: 'ERROR', cx: m.cx, key: 'errors.worker.process_failed', code: String(e?.message || e) });
      });
      return;
    }
  } catch (e) {
    send({ type: 'ERROR', cx: (m as any)?.cx ?? 'unknown', key: 'errors.worker.unexpected', code: String((e as any)?.message || e) });
  }
});

async function processReport(cx: string, input: ReportInput) {
  if (!input || !Array.isArray(input.records)) return err(cx, 'errors.worker.bad_input', 'E_BAD_INPUT');

  const total = input.records.length || 1;
  const chunk = Math.max(1000, Math.floor(total / 50));
  const passMixMap = new Map<string, number>();
  const statusHist = { OK: 0, FAIL: 0, SKIP: 0 } as Record<'OK'|'FAIL'|'SKIP', number>;
  const matrix: string[][] = [];
  const throughput: Array<{ ts: number; mbps: number }> = [];

  let seenRows = new Map<string, number>();
  let processed = 0;

  for (let i = 0; i < total; i++) {
    if (aborted) return send({ type: 'PROGRESS', cx, pct: 0, note: 'worker.aborted' });
    const r = input.records[i];

    const passKind = input.passes[r.passIndex]?.pattern?.kind ?? 'UNKNOWN';
    passMixMap.set(passKind, (passMixMap.get(passKind) ?? 0) + 1);

    if (r.status === 'OK' || r.status === 'FAIL' || r.status === 'SKIP') statusHist[r.status] += 1;

    const rowKey = `${r.target}#${r.block}`;
    let rowIdx = seenRows.get(rowKey);
    if (rowIdx == null) {
      rowIdx = matrix.length;
      seenRows.set(rowKey, rowIdx);
      matrix.push(new Array(input.passes.length).fill('SKIP'));
    }
    matrix[rowIdx][r.passIndex] = r.status;

    if (typeof r.mbps === 'number' && typeof r.ts === 'number') {
      throughput.push({ ts: r.ts, mbps: r.mbps });
    }

    processed++;
    if (processed % chunk === 0 || processed === total) {
      const pct = Math.min(99, Math.round((processed / total) * 100));
      send({ type: 'PROGRESS', cx, pct, note: 'worker.processing' });
      await new Promise(r => setTimeout(r, 0));
    }
  }

  const smoothed = smooth(throughput, 5);

  const passMix = Array.from(passMixMap.entries()).map(([x,y]) => ({ x, y }));

  const out: ReportOutput = {
    passMix,
    statusHistogram: statusHist,
    matrix,
    throughput: smoothed,
    summary: {
      totalRecords: total,
      distinctRows: matrix.length,
      passes: input.passes.length,
    },
  };

  send({ type: 'PROGRESS', cx, pct: 100, note: 'worker.done' });
  send({ type: 'RESULT', cx, result: out });
}

function smooth(points: Array<{ ts: number; mbps: number }>, w: number) {
  if (points.length <= w) return points;
  const out: typeof points = [];
  let sum = 0;
  for (let i = 0; i < points.length; i++) {
    sum += points[i].mbps;
    if (i >= w) sum -= points[i - w].mbps;
    const avg = i >= w - 1 ? sum / w : points[i].mbps;
    out.push({ ts: points[i].ts, mbps: avg });
  }
  return out;
}

