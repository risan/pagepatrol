<script setup lang="ts">
import type { Breakdown } from '../shared/types';
import ActivityByHour from './ActivityByHour.vue';
import Audience from './Audience.vue';

defineProps<{ data: Breakdown }>();
const emit = defineEmits<{ filter: [patch: Record<string, string | null>] }>();
</script>

<template>
  <div class="dashboard-stack">
    <Audience :data="data" @filter="emit('filter', $event)" />
    <ActivityByHour :data="data" />
  </div>
</template>
