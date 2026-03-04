<template>
  <section class="section">
    <div class="container">
      <Toolbar>
        <template #left>
          <h2 class="title is-4">{{ $t('wizard.title') }}</h2>
        </template>
        <template #right>
          <!-- Dual Mode toggle: disk erase vs file shredder -->
          <div class="field is-grouped is-align-items-center">
            <label class="checkbox">
              <input type="checkbox" v-model="dualMode" />
              <span class="is-size-7">{{ $t('wizard.dual_mode') }}</span>
            </label>
          </div>
        </template>
      </Toolbar>

      <!-- Steps -->
      <nav class="breadcrumb is-small" aria-label="breadcrumbs">
        <ul>
          <li :class="{ 'is-active': step==='scan' }"><a>{{ $t('wizard.step.scan') }}</a></li>
          <li :class="{ 'is-active': step==='plan' }"><a>{{ $t('wizard.step.plan') }}</a></li>
          <li :class="{ 'is-active': step==='run' }"><a>{{ $t('wizard.step.run') }}</a></li>
          <li :class="{ 'is-active': step==='verify' }"><a>{{ $t('wizard.step.verify') }}</a></li>
        </ul>
      </nav>

      <ScanPanel
        v-if="step==='scan'"
        @back="toDashboard"
        @next="onScanNext"
      />

      <PlanPanel
        v-if="step==='plan'"
        :targets="targets"
        @back="step='scan'"
        @next="onPlanNext"
      />

      <RunPanel
        v-if="step==='run'"
        :plan-id="planId"
        @started="onRunStarted"
        @back="step='plan'"
        @next="step='verify'"
      />

      <VerifyPanel
        v-if="step==='verify'"
        :plan-id="planId"
        :run-id="runId"
        @back="step='run'"
      />
    </div>
  </section>
</template>

<script setup lang="ts">


import { ref } from 'vue';
import { useRouter } from 'vue-router';
import Toolbar from '@/components/common/Toolbar.vue';
import ScanPanel from '@/components/wizard/ScanPanel.vue';
import PlanPanel from '@/components/wizard/PlanPanel.vue';
import RunPanel from '@/components/wizard/RunPanel.vue';
import VerifyPanel from '@/components/wizard/VerifyPanel.vue';
import type { EraseTarget } from '@/services/ipc/types';
import { useToasts } from '@/composables/useToasts';
import { useJobsStore } from '@/stores/jobs';

const router = useRouter();
const toasts = useToasts();
const jobs = useJobsStore();

const step = ref<'scan' | 'plan' | 'run' | 'verify'>('scan');
const dualMode = ref(false);
const targets = ref<EraseTarget[]>([]);
const planId = ref<string>('');
const runId = ref<string>('run-latest');

function toDashboard() { router.push({ name: 'dashboard' }); }

function onScanNext(t: EraseTarget[]) {
  targets.value = t;
  step.value = 'plan';
  console.debug('[wizard.targets]', { count: t.length, dualMode: dualMode.value });
}

function onPlanNext(id: string) {
  planId.value = id;
  if (!planId.value) {
    toasts.warning('errors.wizard.missing_plan');
    return;
  }
  step.value = 'run';
}

function onRunStarted(id: string) {
  runId.value = id;
}
</script>

