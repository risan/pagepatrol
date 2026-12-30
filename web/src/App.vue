<script setup lang="ts">
import { TooltipProvider } from 'reka-ui';
import { watch } from 'vue';
import { RouterView, useRoute } from 'vue-router';
import Shell from './Shell.vue';
import { viewOf } from './traffic/views';
import { entryOfQuery, trafficQuery } from './workspace';

const route = useRoute();

watch(
  () =>
    route.name === 'traffic'
      ? [viewOf(route.params).label, entryOfQuery(trafficQuery(route.query))?.site?.domain]
      : [route.meta.title],
  (titles) => {
    document.title = [...titles, 'PagePatrol'].filter(Boolean).join(' · ');
  },
);
</script>

<template>
  <TooltipProvider :delay-duration="180" :skip-delay-duration="350" disable-hoverable-content>
    <RouterView v-if="route.name === 'login'" />
    <!-- Before the first page is known, there is no name. -->
    <Shell v-else-if="route.name" />
  </TooltipProvider>
</template>
