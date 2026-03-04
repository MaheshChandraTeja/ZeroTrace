

import { createRouter, createWebHashHistory, type RouteRecordRaw } from 'vue-router';
import { useDevicesStore } from '@/stores/devices';
import { useJobsStore } from '@/stores/jobs';
import { useToasts } from '@/composables/useToasts';
import 'vue-router'

declare module 'vue-router' {
  interface RouteMeta {
    titleKey?: string
    preloadDevices?: boolean
    allowWhileBusy?: boolean
  }
}

const routes: RouteRecordRaw[] = [
  {
    path: '/',
    name: 'dashboard',
    meta: { titleKey: 'route.dashboard', allowWhileBusy: true },
    component: () => import('@/views/Dashboard.vue'),
  },
  {
    path: '/erase/file',
    name: 'file-erase',
    meta: { titleKey: 'route.wizard', allowWhileBusy: true },
    component: () => import('@/views/FileErase.vue'),
  },
  {
    path: '/erase/disk',
    name: 'disk-erase',
    meta: { titleKey: 'route.wizard', preloadDevices: true },
    component: () => import('@/views/DiskErase.vue'),
  },
  {
    path: '/devices',
    name: 'devices',
    meta: { titleKey: 'route.devices', preloadDevices: true },
    component: () => import('@/views/Devices.vue'),
  },
  {
    path: '/scheduler',
    name: 'scheduler',
    meta: { titleKey: 'route.scheduler' },
    component: () => import('@/views/Scheduler.vue'),
  },
  {
    path: '/reports',
    name: 'reports',
    meta: { titleKey: 'route.reports' },
    component: () => import('@/views/Reports.vue'),
  },
  {
    path: '/jobs/active',
    name: 'active-jobs',
    meta: { titleKey: 'route.jobs_active', allowWhileBusy: true },
    component: () => import('@/views/ActiveJobs.vue'),
  },
  {
    path: '/logs',
    name: 'logs',
    meta: { titleKey: 'route.logs' },
    component: () => import('@/views/Logs.vue'),
  },
  {
    path: '/settings',
    name: 'settings',
    meta: { titleKey: 'route.settings', allowWhileBusy: true },
    component: () => import('@/views/Settings.vue'),
  },
];

const router = createRouter({
  history: createWebHashHistory(),
  routes,
  scrollBehavior() { return { top: 0 }; },
});



let devicesPreloaded = false;

router.beforeEach(async (to, _from) => {
  const jobs = useJobsStore();
  const toasts = useToasts();

  if (jobs.isBusy && to.meta?.allowWhileBusy !== true) {
    console.debug('[nav.block.busy]', { to: to.fullPath });
    toasts.warning('nav.block_busy');
    return false;
  }

  if (to.meta?.preloadDevices) {
    try {
      const devStore = useDevicesStore();
      if (!devicesPreloaded || devStore.list.length === 0) {
        await devStore.refresh();
        devStore.watchThermals().catch(() => {})
        devicesPreloaded = true;
      }
    } catch (e) {
      console.warn('[nav.preload.devices.err]', e);
    }
  }

  return true;
});

export default router;

