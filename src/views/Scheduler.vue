<template>
  <section class="section page-scheduler">
    <div class="container">
      <Toolbar>
        <template #left><h2 class="title is-4">{{ $t('scheduler.title') }}</h2></template>
        <template #right>
          <button class="button is-small" @click="refresh">{{ $t('common.refresh') }}</button>
          <button class="button is-primary is-small" @click="openForm=true">{{ $t('scheduler.list.add') }}</button>
        </template>
      </Toolbar>

      <ScheduleList @create="openForm=true" />

      <Modal :open="openForm" title-key="scheduler.form.modal_title" @close="openForm=false">
        <ScheduleForm @saved="onSaved" @cancel="openForm=false" />
      </Modal>
    </div>
  </section>
</template>

<script setup lang="ts">


import { ref, onMounted } from 'vue';
import Toolbar from '@/components/common/Toolbar.vue';
import Modal from '@/components/common/Modal.vue';
import ScheduleList from '@/components/scheduler/ScheduleList.vue';
import ScheduleForm from '@/components/scheduler/ScheduleForm.vue';
import { useSchedulerStore } from '@/stores/scheduler';
import '@/styles/Scheduler.scss';

const sched = useSchedulerStore();
const openForm = ref(false);

onMounted(() => { refresh(); });

function refresh() { void sched.fetch(); }
function onSaved() { openForm.value = false; refresh(); }
</script>

