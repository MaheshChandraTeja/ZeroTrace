<template>
  <div class="zt-shell">
    <aside class="zt-sidebar">
      <div class="zt-brand">
        <span class="icon brand-icon"><i class="mdi mdi-shield-lock-outline" /></span>
        <span class="brand-name">{{ $t('app.brand') }}</span>
      </div>
      <nav class="menu">
        <p class="menu-label">{{ $t('nav.general') }}</p>
        <ul class="menu-list">
          <li>
            <RouterLink :to="{ name: 'dashboard' }" :class="{ 'is-active': isActive('dashboard') }">
              <span class="icon"><i class="mdi mdi-view-dashboard-outline" /></span>
              <span>{{ $t('route.dashboard') }}</span>
            </RouterLink>
          </li>
          <li>
            <RouterLink :to="{ name: 'devices' }" :class="{ 'is-active': isActive('devices') }">
              <span class="icon"><i class="mdi mdi-harddisk" /></span>
              <span>{{ $t('route.devices') }}</span>
            </RouterLink>
          </li>
        </ul>

        <p class="menu-label">{{ $t('nav.operations') }}</p>
        <ul class="menu-list">
          <li>
            <RouterLink :to="{ name: 'file-erase' }" :class="{ 'is-active': isActive('file-erase') }">
              <span class="icon"><i class="mdi mdi-file-remove-outline" /></span>
              <span>{{ $t('file_erase.title') }}</span>
            </RouterLink>
          </li>
          <li>
            <RouterLink :to="{ name: 'disk-erase' }" :class="{ 'is-active': isActive('disk-erase') }">
              <span class="icon"><i class="mdi mdi-harddisk-remove" /></span>
              <span>{{ $t('disk_erase.title') }}</span>
            </RouterLink>
          </li>
        </ul>

        <p class="menu-label">{{ $t('nav.insights') }}</p>
        <ul class="menu-list">
          <li>
            <RouterLink :to="{ name: 'reports' }" :class="{ 'is-active': isActive('reports') }">
              <span class="icon"><i class="mdi mdi-history" /></span>
              <span>{{ $t('reports.title') }}</span>
            </RouterLink>
          </li>
          <li>
            <RouterLink :to="{ name: 'active-jobs' }" :class="{ 'is-active': isActive('active-jobs') }">
              <span class="icon"><i class="mdi mdi-progress-clock" /></span>
              <span>{{ $t('route.jobs_active') }}</span>
            </RouterLink>
          </li>
          <li>
            <RouterLink :to="{ name: 'logs' }" :class="{ 'is-active': isActive('logs') }">
              <span class="icon"><i class="mdi mdi-clipboard-list-outline" /></span>
              <span>{{ $t('route.logs') }}</span>
            </RouterLink>
          </li>
        </ul>

        <p class="menu-label">{{ $t('nav.system') }}</p>
        <ul class="menu-list">
          <li>
            <RouterLink :to="{ name: 'settings' }" :class="{ 'is-active': isActive('settings') }">
              <span class="icon"><i class="mdi mdi-cog-outline" /></span>
              <span>{{ $t('route.settings') }}</span>
            </RouterLink>
          </li>
        </ul>
      </nav>
    </aside>

    <main class="zt-content">
      <RouterView />
    </main>
  </div>
  
</template>

<script setup lang="ts">
import { RouterLink, RouterView, useRoute } from 'vue-router';
import { useTheme } from '@/composables/useTheme';

const route = useRoute();
const isActive = (name: string) => route.name === name;
const modeIs = (_m: string) => false;
useTheme();
</script>

<style scoped>
.zt-shell {
  display: grid;
  grid-template-columns: 240px 1fr;
  min-height: 100vh;
  background: var(--zt-bg);
}
.zt-sidebar {
  position: sticky;
  top: 0;
  align-self: start;
  height: 100vh;
  padding: 1rem 1rem 2rem 1rem;
  border-right: 1px solid var(--zt-border);
  background: var(--zt-surface);
}
.zt-brand {
  display: flex; align-items: center; gap: .5rem;
  font-weight: 700; font-size: 1.1rem; margin: .25rem .25rem 1rem;
}
.brand-icon { color: #0ea5e9; }
.brand-name { letter-spacing: .2px; }
.menu .icon { margin-right: .5rem; }
.menu a.router-link-active, .menu a.is-active { background: #f1f5f9; border-radius: 8px; }
.menu-list a { display: flex; align-items: center; gap: .5rem; }
.menu-label { margin-top: .75rem; color: #94a3b8; }

.zt-content { padding: 0; }


@media (max-width: 1024px) {
  .zt-shell { grid-template-columns: 72px 1fr; }
  .zt-sidebar { padding-left: .5rem; padding-right: .5rem; }
  .zt-sidebar .brand-name { display: none; }
  .zt-sidebar .menu-list a span:not(.icon) { display: none; }
  .zt-sidebar .menu-list a { justify-content: center; }
}
</style>

