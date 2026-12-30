<script setup lang="ts">
import { computed } from 'vue';
import type { CheckedDay } from './types';
import { dayMarks, marksLabel, type Period } from './uptime';

const props = defineProps<{ days: CheckedDay[]; today: number; period: Period }>();
const marks = computed(() => dayMarks(props.days, props.today, props.period));
</script>

<template>
  <svg
    class="strip"
    :viewBox="`0 0 ${marks.length * 4 - 1} 20`"
    preserveAspectRatio="none"
    role="img"
    :aria-label="marksLabel(marks, period)"
  >
    <rect v-for="(mark, index) in marks" :key="mark.day" :class="mark.state" :x="index * 4" width="3" height="20">
      <title>{{ mark.text }}</title>
    </rect>
  </svg>
</template>

<style scoped>
.strip {
  display: block;
  width: 100%;
  height: 20px;
}
.none {
  fill: var(--track);
}
.good {
  fill: #35b07c;
}
.some {
  fill: #eeab12;
}
.bad {
  fill: var(--red);
}
rect:hover {
  opacity: 0.7;
}
</style>
