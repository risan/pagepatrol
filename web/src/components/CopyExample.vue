<script setup lang="ts">
import CodeExample from './CodeExample.vue';
import CopyButton from './CopyButton.vue';

defineProps<{ title: string; code: string; language?: 'javascript' | 'xml'; disabled?: boolean }>();
</script>

<template>
  <section class="example">
    <header>
      <h3>{{ title }}</h3>
      <CopyButton :text="code" :what="title" :disabled="disabled" />
    </header>
    <CodeExample :code="code" :language="language" :label="title" />
  </section>
</template>

<style scoped>
.example {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 7px;
}
header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}
h3 {
  margin: 0;
  color: var(--ink);
  font-size: 12px;
  font-weight: 650;
}
</style>
