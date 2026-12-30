<script setup lang="ts">
import { defineAsyncComponent, onBeforeUnmount, onMounted, ref } from 'vue';
import type { Breakdown } from '../shared/types';

// The globe, the map and the flags are the heaviest part of the report, and they are at its end.
const Audience = defineAsyncComponent(() => import('./Audience.vue'));

defineProps<{ data: Breakdown }>();
const emit = defineEmits<{ filter: [patch: Record<string, string | null>] }>();
const host = ref<HTMLElement>();
const wanted = ref(typeof IntersectionObserver === 'undefined');
let observer: IntersectionObserver | undefined;

function load(): void {
  wanted.value = true;
  observer?.disconnect();
}

onMounted(() => {
  window.addEventListener('beforeprint', load);

  if (!wanted.value) {
    observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          load();
        }
      },
      { rootMargin: '600px' },
    );
    observer.observe(host.value!);
  }
});
onBeforeUnmount(() => {
  window.removeEventListener('beforeprint', load);
  observer?.disconnect();
});
</script>

<template>
  <div ref="host" class="audience-slot">
    <Audience v-if="wanted" :data="data" @filter="emit('filter', $event)" />
  </div>
</template>

<style scoped>
/* About the smallest height of the section, so that the page does not grow under the reader. */
.audience-slot {
  min-height: 44rem;
}
</style>
