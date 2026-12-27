<script setup lang="ts">
import { ref } from 'vue';
import { errorText } from '../api';
import ReportDialog from './ReportDialog.vue';

const props = defineProps<{
  title: string;
  text: string;
  action: string;
  /** The dialog closes when it is done, and shows why when it fails. */
  run: () => Promise<unknown>;
}>();
const emit = defineEmits<{ close: [] }>();
const busy = ref(false);
const error = ref('');

async function confirm(): Promise<void> {
  busy.value = true;
  error.value = '';

  try {
    await props.run();
    emit('close');
  } catch (cause) {
    error.value = errorText(cause);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <ReportDialog :title="title" :locked="busy" @close="emit('close')">
    <p>{{ text }}</p>
    <p v-if="error" class="mt-3" role="alert">{{ error }}</p>
    <footer>
      <button class="btn" type="button" :disabled="busy" autofocus @click="emit('close')">Cancel</button>
      <button class="btn btn-danger" type="button" :disabled="busy" @click="confirm">{{ action }}</button>
    </footer>
  </ReportDialog>
</template>

<style scoped>
footer {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 16px;
}
</style>
