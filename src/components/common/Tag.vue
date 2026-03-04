<template>
  <span class="tag" :class="cls"><slot /></span>
</template>

<script setup lang="ts">


const props = withDefaults(defineProps<{
  kind?: 'neutral'|'info'|'success'|'warning'|'danger';
  light?: boolean;
  outlined?: boolean;
}>(), { kind: 'neutral', light: true, outlined: false });

const cls = computed(() => {
  const map: Record<string,string> = {
    neutral: '',
    info: 'is-info',
    success: 'is-success',
    warning: 'is-warning',
    danger: 'is-danger',
  };
  return [
    map[props.kind],
    props.light ? 'is-light' : '',
    props.outlined ? 'is-outlined' : '',
  ].join(' ').trim();
});
</script>

