<template>
  <div
    class="zt-drop box has-text-centered"
    :class="{ 'has-background-light': hovering }"
    @dragover.prevent="onDragOver"
    @dragleave="onDragLeave"
    @drop.prevent="onDropDom"
    role="region"
    :aria-label="$t(ariaLabelKey)"
    ref="zoneRef"
  >
    <slot name="icon">
      <span class="icon is-large"><i class="mdi mdi-folder-arrow-down-outline" /></span>
    </slot>
    <div class="is-size-6">
      {{ $t(hintKey) }}
    </div>
    <div v-if="paths.length" class="mt-3">
      <ul class="is-size-7">
        <li v-for="p in paths" :key="p"><code>{{ p }}</code></li>
      </ul>
    </div>
  </div>
</template>

<script setup lang="ts">


import { ref, onMounted } from 'vue';
import { useDragDrop } from '@/composables/useDragDrop';

const props = withDefaults(defineProps<{
  safeList?: string[];
  confirmKey?: string;
  maxItems?: number;
  hintKey: string;
  ariaLabelKey: string;
}>(), {
  safeList: () => [],
  confirmKey: 'common.drop.confirm',
  maxItems: 128,
});

const emit = defineEmits<{ (e: 'change', paths: string[]): void }>();

const paths = ref<string[]>([]);
const zoneRef = ref<HTMLElement | null>(null);

const { hovering, bindFallback } = useDragDrop(
  {
    safeList: props.safeList,
    confirmKey: props.confirmKey,
    maxItems: props.maxItems,
    confirm: async (key, meta) => {
      console.debug('[FileDropZone.confirm]', { key, meta });
      return true;
    },
  },
  ({ paths: next }) => {
    paths.value = Array.from(new Set([...paths.value, ...next]));
    emit('change', paths.value);
  },
);

function onDragOver() {  }
function onDragLeave() {  }
function onDropDom() {  }

onMounted(() => {
  if (zoneRef.value) bindFallback(zoneRef.value);
});
</script>

<style scoped>
.zt-drop { cursor: pointer; user-select: none; }
</style>

