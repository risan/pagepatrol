<script setup lang="ts">
/** Stands in for a part of the page that has its own file, while that file loads or when it did not come. */
defineProps<{ error?: Error }>();

function reload(): void {
  window.location.reload();
}
</script>

<template>
  <div v-if="error" class="error-panel" role="alert">
    <p>This part did not load.</p>
    <div><button class="btn" type="button" @click="reload">Reload the page</button></div>
  </div>
  <p v-else class="muted" role="status">Loading…</p>
</template>
