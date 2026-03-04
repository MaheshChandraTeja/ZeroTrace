<template>
  <div class="box">
    <div class="is-flex is-justify-content-space-between is-align-items-center mb-2">
      <div>
        <strong>{{ $t('reports.matrix.title') }}</strong>
        <div class="is-size-7 has-text-grey mt-1">{{ $t('reports.matrix.legend') }}</div>
      </div>
      <div class="matrix-summary is-size-7">
        <span class="tag zt-ok">{{ $t('reports.matrix.ok') }}: {{ counts.ok }}</span>
        <span class="tag zt-fail">{{ $t('reports.matrix.fail') }}: {{ counts.fail }}</span>
        <span class="tag zt-skip">{{ $t('reports.matrix.skip') }}: {{ counts.skip }}</span>
        <span class="tag zt-unk">{{ $t('reports.matrix.unknown') }}: {{ counts.unknown }}</span>
      </div>
    </div>

    <div class="zt-grid" role="grid" :aria-label="$t('reports.matrix.aria')">
      <div class="zt-row zt-header" role="row">
        <div class="zt-cell zt-th zt-row-label">
          <span class="col-chip">{{ $t('reports.matrix.target') }}</span>
        </div>
        <div v-for="(p, c) in cols" :key="c" class="zt-cell zt-th zt-col-label" role="columnheader">
          <span class="col-chip" :title="colLabels[c] ?? `#${c + 1}`">#{{ c + 1 }}</span>
          <span class="pass-label" v-if="colLabels[c]">{{ colLabels[c] }}</span>
        </div>
      </div>

      <div
        v-for="(row, r) in rows"
        :key="r"
        class="zt-row"
        role="row"
      >
        <div class="zt-cell zt-th zt-row-label" role="rowheader" :title="rowHints[r] ?? (rowLabels[r] ?? String(r))">
          <code>{{ rowLabels[r] ?? r }}</code>
        </div>
        <div
          v-for="(status, c) in cols"
          :key="`${r}:${c}`"
          class="zt-cell"
          :class="cellClass(matrix[r][c])"
          :title="cellTitle(matrix[r][c], r, c)"
          role="gridcell"
        />
      </div>
    </div>

    <div v-if="!matrix?.length" class="has-text-grey has-text-centered is-size-7 mt-3">
      {{ $t('reports.matrix.empty') }}
    </div>
  </div>
</template>

<script setup lang="ts">


import { computed } from 'vue';
import { useI18n } from 'vue-i18n';

const props = withDefaults(defineProps<{
  matrix: Array<Array<number | string>>;
  rowLabels?: string[];
  rowHints?: string[];
  colLabels?: string[];
  colCount?: number;
}>(), { colCount: 0 });

const { t } = useI18n();

const rowLabels = computed(() => props.rowLabels ?? []);
const rowHints = computed(() => props.rowHints ?? []);
const colLabels = computed(() => props.colLabels ?? []);
const rows = computed(() => props.matrix.length);
const cols = computed(() => Math.max(props.colCount, Math.max(0, ...props.matrix.map(r => r.length))));
const counts = computed(() => {
  const out = { ok: 0, fail: 0, skip: 0, unknown: 0 };
  for (const row of props.matrix) {
    for (const cell of row) {
      const s = String(cell);
      if (s === '0' || s === 'OK') out.ok += 1;
      else if (s === '1' || s === 'FAIL') out.fail += 1;
      else if (s === '2' || s === 'SKIP') out.skip += 1;
      else out.unknown += 1;
    }
  }
  return out;
});

function cellClass(v: number | string | undefined) {
  const s = String(v);
  if (s === '0' || s === 'OK') return 'zt-ok';
  if (s === '1' || s === 'FAIL') return 'zt-fail';
  if (s === '2' || s === 'SKIP') return 'zt-skip';
  return 'zt-unk';
}
function cellTitle(v: number | string | undefined, r: number, c: number) {
  const s = String(v);
  const status =
    (s === '0' || s === 'OK') ? t('reports.matrix.tip_ok') :
    (s === '1' || s === 'FAIL') ? t('reports.matrix.tip_fail') :
    (s === '2' || s === 'SKIP') ? t('reports.matrix.tip_skip') :
    t('reports.matrix.tip_unknown');
  const target = rowHints.value[r] ?? rowLabels.value[r] ?? String(r);
  const pass = colLabels.value[c] ?? `#${c + 1}`;
  return `${status} â€¢ ${target} â€¢ ${pass}`;
}
</script>

<style scoped>
.matrix-summary { display: flex; gap: 6px; flex-wrap: wrap; }
.matrix-summary .tag { border: 1px solid transparent; }
.zt-grid { display: grid; gap: 6px; }
.zt-row { display: grid; grid-template-columns: minmax(120px, 220px) repeat(var(--cols, 8), 22px); gap: 6px; }
.zt-header { position: sticky; top: 0; background: white; z-index: 1; }
.zt-cell { width: 22px; height: 22px; border-radius: 4px; background: #f3f4f6; border: 1px solid #e5e7eb; }
.zt-th { font-size: 11px; color: #6b7280; }
.zt-row-label { width: auto; height: auto; display: flex; align-items: center; padding: 2px 6px; }
.zt-col-label { width: 22px; height: auto; text-align: center; }
.pass-idx { font-size: 10px; line-height: 1; }
.pass-label { font-size: 9px; line-height: 1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.zt-ok { background: #86efac; border-color: #16a34a; }
.zt-fail { background: #fecaca; border-color: #dc2626; }
.zt-skip { background: #bfdbfe; border-color: #2563eb; }
.zt-unk { background: #e5e7eb; border-color: #9ca3af; }
</style>

<script lang="ts">

export default {
  mounted() {
    const root = (this.$el as HTMLElement).querySelector('.zt-grid') as HTMLElement | null;
    if (root) root.style.setProperty('--cols', String(Math.max(1, (this as any).$props.colCount || 0 || Math.max(0, ...((this as any).$props.matrix || []).map((r: any) => r.length)))));
  },
  updated() {
    const root = (this.$el as HTMLElement).querySelector('.zt-grid') as HTMLElement | null;
    if (root) root.style.setProperty('--cols', String(Math.max(1, (this as any).$props.colCount || 0 || Math.max(0, ...((this as any).$props.matrix || []).map((r: any) => r.length)))));
  },
};
</script>

