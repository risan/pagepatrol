<script setup lang="ts">
import { capitalize } from '../format';
import type { Level } from './types';

defineProps<{ level: Level }>();
</script>

<template>
  <span class="level" :data-level="level">{{ capitalize(level) }}</span>
</template>

<style scoped>
.level {
  flex: none;
  padding: 1px 7px;
  border-radius: 999px;
  background: #fdeeee;
  color: #a92424;
  font-size: 11px;
  font-weight: 600;
  line-height: 17px;
}
.level[data-level='warning'] {
  background: #fdf3df;
  color: #865006;
}
.level[data-level='info'] {
  background: #e9f1fb;
  color: #2c5b98;
}
</style>
