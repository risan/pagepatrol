<script setup lang="ts">
import { TooltipProvider } from 'reka-ui';
import { watch } from 'vue';
import { RouterView, useRoute } from 'vue-router';
import Shell from './Shell.vue';
import { entryOfQuery, trafficQuery } from './workspace';

const route = useRoute();

watch(
  () => (route.name === 'traffic' && entryOfQuery(trafficQuery(route.query))?.site?.domain) || route.meta.title,
  (title) => {
    document.title = [title, 'PagePatrol'].filter(Boolean).join(' · ');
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
