<template>
  <section>
    <h3 class="title is-5">{{ $t('wizard.plan.title') }}</h3>
    <p class="subtitle is-6 has-text-grey">{{ $t('wizard.plan.subtitle') }}</p>

    <div class="columns">
      <div class="column is-half">
        <!-- Profile selector -->
        <div class="box">
          <label class="label is-small">{{ $t('wizard.plan.profile') }}</label>
          <div class="select is-fullwidth">
            <select v-model="selectedProfileId">
              <option :value="''">{{ $t('wizard.plan.profile_none') }}</option>
              <option v-for="p in profiles" :key="p.id" :value="p.id">
                {{ p.label }}
              </option>
            </select>
          </div>

          <div v-if="selectedProfile" class="mt-3">
            <article class="message is-info is-small">
              <div class="message-body">
                <code>{{ selectedProfile.engine_profile }}</code>
              </div>
            </article>
          </div>
        </div>

        <!-- Verify mode -->
        <div class="box">
          <label class="label is-small">{{ $t('wizard.plan.verify') }}</label>
          <div class="buttons are-small">
            <button
              class="button"
              :class="{ 'is-link is-light': verifyKind === 'SAMPLE' }"
              @click="setVerifySample"
            >
              {{ $t('wizard.plan.verify_sample') }}
            </button>
            <button
              class="button"
              :class="{ 'is-link is-light': verifyKind === 'FULL' }"
              @click="setVerifyFull"
            >
              {{ $t('wizard.plan.verify_full') }}
            </button>
          </div>
          <div v-if="verifyKind === 'SAMPLE'" class="is-size-7 has-text-grey">
            {{ $t('wizard.plan.sample_hint') }}
          </div>
        </div>
      </div>

      <div class="column is-half">
        <!-- Manual pass builder -->
        <div class="box">
          <div class="is-flex is-justify-content-space-between is-align-items-center">
            <label class="label is-small">{{ $t('wizard.plan.passes') }}</label>
            <div>
              <button class="button is-small" @click="addPass('ZERO')">{{ $t('wizard.plan.add_zero') }}</button>
              <button class="button is-small" @click="addPass('ONES')">{{ $t('wizard.plan.add_ones') }}</button>
              <button class="button is-small" @click="addPass('RANDOM')">{{ $t('wizard.plan.add_random') }}</button>
            </div>
          </div>

          <table class="table is-fullwidth is-narrow">
            <thead>
              <tr>
                <th>#</th>
                <th>{{ $t('wizard.plan.pattern') }}</th>
                <th>{{ $t('wizard.plan.verify_after') }}</th>
                <th class="has-text-right">{{ $t('common.remove') }}</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="(p, idx) in passes" :key="idx">
                <td>{{ idx + 1 }}</td>
                <td><code>{{ p.pattern.kind }}</code></td>
                <td>
                  <label class="checkbox">
                    <input type="checkbox" v-model="p.verify_after" />
                  </label>
                </td>
                <td class="has-text-right">
                  <button class="button is-small" @click="removePass(idx)">
                    {{ $t('common.remove') }}
                  </button>
                </td>
              </tr>
              <tr v-if="passes.length === 0">
                <td colspan="4" class="has-text-grey has-text-centered">
                  {{ $t('wizard.plan.no_passes') }}
                </td>
              </tr>
            </tbody>
          </table>
        </div>

        <div class="is-flex is-justify-content-space-between mt-3">
          <button class="button" @click="$emit('back')">
            {{ $t('common.back') }}
          </button>
          <button class="button is-primary" :disabled="!canContinue" @click="proceed">
            {{ $t('common.next') }}
          </button>
        </div>
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">


import { computed, reactive, ref, watch } from 'vue';
import type { AdaptiveProfile, ErasePass, ErasePlan } from '@/services/ipc/types';
import { useSettingsStore } from '@/stores/settings';
import { useJobsStore } from '@/stores/jobs';
import { safeParsePlan } from '@/services/validation/schemas';
import { useToasts } from '@/composables/useToasts';
import { nanoid } from 'nanoid';

const props = defineProps<{ targets: Array<{ kind: 'DEVICE' | 'FILE' | 'FOLDER'; path: string; len?: number }> }>();
const emit = defineEmits<{ (e: 'next', planId: string): void; (e: 'back'): void }>();

const settings = useSettingsStore();
const jobs = useJobsStore();
const toasts = useToasts();

const profiles = computed<AdaptiveProfile[]>(() => settings.profiles);
const selectedProfileId = ref<string>('');
const selectedProfile = computed(() => profiles.value.find(p => p.id === selectedProfileId.value) || null);

const passes = reactive<ErasePass[]>([]);
const verifyKind = ref<'SAMPLE' | 'FULL'>('SAMPLE');
const sampleCount = ref(64);
const sampleLen = ref(4096);

watch(selectedProfileId, id => {
  console.debug('[wizard.plan.profile]', { id });
});

function addPass(kind: 'ZERO' | 'ONES' | 'RANDOM') {
  passes.push({ pattern: { kind }, verify_after: false });
}
function removePass(idx: number) {
  passes.splice(idx, 1);
}
function setVerifySample() { verifyKind.value = 'SAMPLE'; }
function setVerifyFull() { verifyKind.value = 'FULL'; }

const canContinue = computed(() => props.targets.length > 0 && (passes.length > 0 || selectedProfile.value));

async function proceed() {
  const plan: ErasePlan = {
    id: `plan_${nanoid(8)}`,
    targets: props.targets,
    passes: passes.length ? passes : [{ pattern: { kind: 'ZERO' } }],
    chunk_size: 4 * 1024 * 1024,
  };
  const ok = safeParsePlan(plan);
  if (!ok.ok) {
    console.warn('[wizard.plan.validation]', { issues: ok.issues });
    toasts.error('errors.wizard.plan_invalid');
    return;
  }
  try {
    await jobs.createPlan(plan);
    emit('next', plan.id!);
  } catch (e) {
  }
}
</script>

