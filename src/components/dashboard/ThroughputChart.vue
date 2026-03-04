<template>
  <div class="zt-chart" role="img" :aria-label="$t('dashboard.throughput.aria')">
    <svg :style="{ width: '100%' }" :height="height" viewBox="0 0 100 30" preserveAspectRatio="none">
      <polyline
        v-if="points.length"
        :points="svgPoints"
        fill="none"
        stroke="currentColor"
        stroke-width="1.5"
      />
      <line x1="0" y1="29.5" x2="100" y2="29.5" stroke="#e5e7eb" stroke-width="0.5" />
    </svg>
    <div class="zt-meta">
      <span class="zt-value">{{ $t('dashboard.throughput.now') }}: <strong>{{ current }}</strong></span>
      <span class="zt-value">{{ $t('dashboard.throughput.avg') }}: <strong>{{ average }}</strong></span>
    </div>
  </div>
</template>

<script setup lang="ts">


import { computed } from 'vue';

const props = withDefaults(defineProps<{
  samples?: Array<{ ts: string; mbps: number }>;
  height?: number;
}>(), {
  samples: () => [],
  height: 120,
});

const points = computed(() => props.samples ?? []);
const maxY = computed(() => {
  const m = Math.max(1, ...points.value.map(p => p.mbps));
  return m * 1.1;
});

const svgPoints = computed(() => {
  const n = points.value.length;
  if (!n) return '';
  return points.value.map((p, i) => {
    const x = (i / (n - 1)) * 100;
    const y = 30 - (p.mbps / maxY.value) * 28;
    return `${x.toFixed(2)},${y.toFixed(2)}`;
  }).join(' ');
});

const current = computed(() => {
  const last = points.value.at(-1)?.mbps ?? 0;
  return `${last.toFixed(1)} MB/s`;
});

const average = computed(() => {
  if (!points.value.length) return '0.0 MB/s';
  const sum = points.value.reduce((a, b) => a + b.mbps, 0);
  return `${(sum / points.value.length).toFixed(1)} MB/s`;
});
</script>

<style scoped>
.zt-chart { color: #0ea5e9; }
.zt-meta {
  display: flex; gap: 12px; margin-top: 6px;
  font-size: 12px; color: var(--zt-muted);
}
.zt-value strong { color: var(--zt-text); }
</style>

