<template>
  <div class="modal" :class="{ 'is-active': open }" @keydown.esc="onEsc" aria-modal="true" role="dialog" :aria-label="$t(titleKey)">
    <div class="modal-background" @click="onBackdrop"></div>
    <div class="modal-card" :style="widthStyle">
      <header class="modal-card-head">
        <p class="modal-card-title">{{ $t(titleKey) }}</p>
        <button class="delete" aria-label="close" @click="$emit('close')" />
      </header>
      <section class="modal-card-body">
        <slot />
      </section>
      <footer class="modal-card-foot">
        <slot name="actions" />
      </footer>
    </div>
  </div>
</template>

<script setup lang="ts">

const props = withDefaults(defineProps<{
  open: boolean;
  titleKey: string;
  width?: string;
  closeOnBackdrop?: boolean;
  closeOnEsc?: boolean;
}>(), {
  width: '720px',
  closeOnBackdrop: true,
  closeOnEsc: true,
});

defineEmits<{ (e: 'close'): void }>();

const widthStyle = computed(() => ({ width: props.width }));

function onBackdrop() {
  if (props.closeOnBackdrop) { emit('close'); }
}
function onEsc() {
  if (props.closeOnEsc) { emit('close'); }
}
</script>

