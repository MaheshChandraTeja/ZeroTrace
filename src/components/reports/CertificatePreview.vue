<template>
  <div class="box">
    <div class="is-flex is-justify-content-space-between is-align-items-center mb-2">
      <strong>{{ $t('reports.cert.title') }}</strong>
      <div class="buttons are-small">
        <button class="button" @click="openInFolder">{{ $t('reports.cert.open_folder') }}</button>
        <button class="button is-link" @click="$emit('refresh')">{{ $t('common.refresh') }}</button>
      </div>
    </div>

    <table class="table is-fullwidth is-narrow">
      <tbody>
        <tr>
          <th>{{ $t('reports.cert.job_id') }}</th>
          <td><code>{{ meta.job_id }}</code></td>
        </tr>
        <tr>
          <th>{{ $t('reports.cert.run_id') }}</th>
          <td><code>{{ meta.run_id }}</code></td>
        </tr>
        <tr>
          <th>{{ $t('reports.cert.path') }}</th>
          <td><code>{{ meta.path }}</code></td>
        </tr>
      </tbody>
    </table>

    <article class="message is-info is-small">
      <div class="message-body">
        {{ $t('reports.cert.note') }}
      </div>
    </article>
  </div>
</template>

<script setup lang="ts">


import type { CertificateMeta } from '@/services/ipc/types';
import { useToasts } from '@/composables/useToasts';

const props = defineProps<{ meta: CertificateMeta }>();
defineEmits<{ (e: 'refresh'): void }>();

const toasts = useToasts();

async function openInFolder() {
  try {
    const mod = await import('@tauri-apps/plugin-shell').catch(() => null);
    if (mod?.open) {
      await mod.open(props.meta.path);
    } else {
      console.warn('[cert.open.fallback]', { path: props.meta.path });
      toasts.info('reports.cert.open_fallback', { path: props.meta.path });
    }
  } catch (e) {
    console.error('[cert.open.err]', e);
    toasts.error('errors.reports.open_folder_failed');
  }
}
</script>

