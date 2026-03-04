<template>
  <nav class="zt-toolbar">
    <div class="zt-left">
      <slot name="left" />
    </div>
    <div class="zt-center">
      <slot name="center" />
    </div>
    <div class="zt-right">
      <slot name="right" />
    </div>
  </nav>
</template>

<script setup lang="ts">

</script>

<style scoped>
.zt-toolbar {
  display: grid;
  grid-template-columns: 1fr auto 1fr;
  align-items: center;
  gap: 12px;
  padding: 8px 10px;
  border-bottom: 1px solid #e5e7eb;
  background: #fff;
}
.zt-left { justify-self: start; }
.zt-center { justify-self: center; }
.zt-right { justify-self: end; display: inline-flex; gap: 8px; }
</style>

