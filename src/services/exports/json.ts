

function stableStringify(value: unknown, space = 2): string {
  const seen = new WeakSet<object>();
  const order = (obj: any) =>
    Object.keys(obj).sort().reduce((acc: any, k) => (acc[k] = obj[k], acc), {});
  const replacer = (_k: string, v: any) => {
    if (v && typeof v === 'object') {
      if (seen.has(v)) return '[Circular]';
      seen.add(v);
      return Array.isArray(v) ? v : order(v);
    }
    return v;
  };
  return JSON.stringify(value, replacer, space);
}

export function toJsonUrl(data: unknown) {
  const content = stableStringify(data, 2);
  const blob = new Blob([content], { type: 'application/json;charset=utf-8' });
  const url = URL.createObjectURL(blob);
  const revoke = () => URL.revokeObjectURL(url);
  console.debug('[export.json.ok]', { bytes: content.length });
  return { url, revoke };
}

