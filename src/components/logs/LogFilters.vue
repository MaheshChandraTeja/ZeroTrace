<template>
  <div class="field is-grouped is-align-items-center">
    <div class="control">
      <label class="checkbox mr-2" v-for="l in all" :key="l">
        <input type="checkbox" :checked="levels.has(l)" @change="toggle(l)" />
        <span class="is-size-7">{{ $t(`logs.level.${l.toLowerCase()}`) }}</span>
      </label>
    </div>
    <div class="control is-expanded">
      <input
        class="input is-small"
        type="search"
        v-model.trim="q"
        :placeholder="$t('logs.search_ph')"
        @input="apply"
      />
    </div>
    <div class="control">
      <button class="button is-small" @click="$emit('export')">{{ $t('common.export') }}</button>
    </div>
  </div>
</template>

<script setup lang="ts">


import { ref, watch } from 'vue';

type Level = 'TRACE'|'DEBUG'|'INFO'|'WARN'|'ERROR';

const emit = defineEmits<{ (e: 'change', v: { level: Set<Level>; q: string }): void; (e: 'export'): void }>();

const all: Level[] = ['TRACE','DEBUG','INFO','WARN','ERROR'];
const levels = ref<Set<Level>>(new Set(['INFO','WARN','ERROR']));
const q = ref('');

function toggle(l: Level) {
  const next = new Set(levels.value);
  if (next.has(l)) next.delete(l);
  else next.add(l);
  levels.value = next;
  apply();
}

let t: number | null = null;
function apply() {
  if (t) clearTimeout(t);
  t = window.setTimeout(() => {
    emit('change', { level: new Set(levels.value), q: q.value });
  }, 150);
}

watch(q, apply);
</script>

