<script setup lang="ts">
import { defineAsyncComponent } from 'vue';
import PartStatus from '../components/PartStatus.vue';
import type { Breakdown } from '../shared/types';
import ActivityByHour from './ActivityByHour.vue';

// The globe, the map and the flags are the heaviest part of the report.
const Audience = defineAsyncComponent({
  loader: () => import('./Audience.vue'),
  loadingComponent: PartStatus,
  errorComponent: PartStatus,
});

defineProps<{ data: Breakdown }>();
const emit = defineEmits<{ filter: [patch: Record<string, string | null>] }>();
</script>

<template>
  <div class="dashboard-stack">
    <Audience :data="data" @filter="emit('filter', $event)" />
    <ActivityByHour :data="data" />
  </div>
</template>
