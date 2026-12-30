<script setup lang="ts">
import type { Component } from 'vue';
import { RouterLink, useRoute } from 'vue-router';
import { ArrowRightIcon } from '@lucide/vue';
import { formatNumber } from '../format';
import { viewParams, type TrafficView } from './views';

defineProps<{
  title: string;
  icon: Component;
  /** From the most views to the fewest. */
  rows: { key: string; label: string; views: number }[];
  /** The page with the whole list, and the text of the link to it. */
  view: TrafficView;
  more: string;
  empty: string;
}>();
const emit = defineEmits<{ select: [key: string] }>();
const route = useRoute();
</script>

<template>
  <section class="panel top-list" :aria-label="title">
    <header>
      <h2 class="section-title">
        <component :is="icon" aria-hidden="true" />{{ title }}<span class="unit">by page views</span>
      </h2>
      <RouterLink class="more" :to="{ name: 'traffic', params: viewParams(view), query: route.query }">
        {{ more }}<ArrowRightIcon :size="14" aria-hidden="true" />
      </RouterLink>
    </header>
    <ol v-if="rows.length">
      <li v-for="row in rows" :key="row.key" :style="{ '--share': `${(row.views / rows[0].views) * 100}%` }">
        <button type="button" :title="`Filter to ${row.label}`" @click="emit('select', row.key)">
          {{ row.label }}
        </button>
        <span class="tabular-nums">{{ formatNumber(row.views) }}</span>
      </li>
    </ol>
    <p v-else class="muted">{{ empty }}</p>
  </section>
</template>

<style scoped>
.top-list {
  display: grid;
  align-content: start;
  gap: 8px;
}
header,
li,
.more {
  display: flex;
  align-items: center;
}
header {
  justify-content: space-between;
  gap: 8px;
}
.more {
  gap: 4px;
  color: var(--accent-dark);
  font-size: 12px;
  font-weight: 600;
  text-decoration: none;
  white-space: nowrap;
}
.more:hover {
  text-decoration: underline;
}
.unit {
  color: var(--muted);
  font-size: 12px;
  font-weight: 450;
}
ol {
  display: grid;
  gap: 4px;
}
li {
  position: relative;
  justify-content: space-between;
  gap: 12px;
  min-height: 34px;
  padding: 0 10px;
  font-size: 13px;
  font-weight: 600;
}
/* The bar lies behind the text, and its length is the share of the first row. */
li::before {
  content: '';
  position: absolute;
  inset: 0 auto 0 0;
  width: var(--share);
  border-radius: 6px;
  background: var(--chart-wash);
}
li > * {
  position: relative;
}
li button {
  overflow: hidden;
  min-width: 0;
  color: var(--ink);
  font-weight: 500;
  text-align: left;
  text-overflow: ellipsis;
  white-space: nowrap;
  cursor: pointer;
}
li button:hover {
  text-decoration: underline;
}
</style>
