

export interface PdfContentBlock {
  
  headingKey?: string;
  
  data?: unknown;
  
  html?: string;
}

export interface PdfBuildInput {
  
  titleKey: string;
  
  blocks: PdfContentBlock[];
  
  meta?: Record<string, unknown>;
}

export type PdfResult =
  | { kind: 'pdf'; url: string; revoke: () => void }
  | { kind: 'html-fallback'; url: string; revoke: () => void };

async function tryJsPdf(): Promise<any | null> {
  try {
    const mod = await import('jspdf');
    return (mod as any).jsPDF || (mod as any).default || null;
  } catch {
    return null;
  }
}

export async function buildPdf(input: PdfBuildInput): Promise<PdfResult> {
  const JsPdf = await tryJsPdf();
  if (JsPdf) {
    try {
      const doc = new JsPdf({ unit: 'pt', format: 'a4' });
      doc.setFontSize(14);
      doc.text(input.titleKey, 40, 40);
      doc.setFontSize(10);
      let y = 70;
      for (const b of input.blocks) {
        if (b.headingKey) {
          doc.text(b.headingKey, 40, y);
          y += 16;
        }
        if (b.data != null) {
          const str = JSON.stringify(b.data, null, 2);
          const lines = doc.splitTextToSize(str, 520);
          doc.text(lines, 40, y);
          y += 12 * lines.length + 10;
        }
        if (y > 760) { doc.addPage(); y = 40; }
      }
      const blob = doc.output('blob');
      const url = URL.createObjectURL(blob);
      const revoke = () => URL.revokeObjectURL(url);
      console.debug('[export.pdf.ok]', { mode: 'jspdf' });
      return { kind: 'pdf', url, revoke };
    } catch (e) {
      console.warn('[export.pdf.jspdf.err]', e);
    }
  }

  const html = `
<!doctype html><meta charset="utf-8">
<title>${input.titleKey}</title>
<style>
  body { font-family: system-ui, -apple-system, Segoe UI, Roboto, Arial, Noto Sans, sans-serif; color:#111827; margin:20px; }
  h2 { font-size: 14px; margin: 14px 0 6px; }
  pre { font-size: 11px; background:#f8fafc; border:1px solid #e5e7eb; padding:8px; border-radius:6px; overflow:auto; }
  .muted { color:#6b7280; font-size: 12px; }
</style>
<h1>${input.titleKey}</h1>
${input.blocks.map(b => `
  ${b.headingKey ? `<h2>${b.headingKey}</h2>` : ''}
  ${b.html ?? (b.data != null ? `<pre>${escapeHtml(JSON.stringify(b.data, null, 2))}</pre>` : '')}
`).join('\n')}
`.trim();

  const blob = new Blob([html], { type: 'text/html;charset=utf-8' });
  const url = URL.createObjectURL(blob);
  const revoke = () => URL.revokeObjectURL(url);
  console.debug('[export.pdf.ok]', { mode: 'html-fallback' });
  return { kind: 'html-fallback', url, revoke };
}

function escapeHtml(s: string) {
  return s.replace(/[&<>"']/g, (m) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[m]!));
}

