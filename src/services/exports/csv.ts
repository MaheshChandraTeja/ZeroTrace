

export interface CsvExportOptions<T extends object> {
  
  headers?: Array<{ key: keyof T & string; i18nKey: string }>;
  
  bom?: boolean;
  
  sep?: string;
}

export function toCsvUrl<T extends object>(rows: T[], opts?: CsvExportOptions<T>) {
  const sep = opts?.sep ?? ',';
  const headers = opts?.headers ?? Object.keys(rows[0] ?? {}) .map(k => ({ key: k as keyof T & string, i18nKey: k }));
  const encode = (v: unknown) => {
    if (v == null) return '';
    const s = String(v);
    if (/[",\n]/.test(s)) return `"${s.replace(/"/g, '""')}"`;
    return s;
  };

  const lines: string[] = [];
  lines.push(headers.map(h => h.i18nKey).join(sep));
  for (const row of rows) {
    lines.push(headers.map(h => encode((row as any)[h.key])).join(sep));
  }

  const content = (opts?.bom ? '\uFEFF' : '') + lines.join('\n');
  const blob = new Blob([content], { type: 'text/csv;charset=utf-8' });
  const url = URL.createObjectURL(blob);
  const revoke = () => URL.revokeObjectURL(url);
  console.debug('[export.csv.ok]', { rows: rows.length, bytes: content.length });
  return { url, revoke };
}

