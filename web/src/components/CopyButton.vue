<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from 'vue';
import { CheckIcon, CopyIcon } from '@lucide/vue';
import ReportDialog from './ReportDialog.vue';

const props = withDefaults(defineProps<{ text: string; label?: string; what: string; disabled?: boolean }>(), {
  label: 'Copy',
});
const copied = ref(false);
const failed = ref(false);
let timer: number | undefined;

function reset(): void {
  window.clearTimeout(timer);
  copied.value = false;
}

watch(() => props.text, reset);
onBeforeUnmount(reset);

async function copy(): Promise<void> {
  reset();

  try {
    await navigator.clipboard.writeText(props.text);
    copied.value = true;
    timer = window.setTimeout(reset, 2000);
  } catch {
    failed.value = true;
  }
}
</script>

<template>
  <button class="btn copy" type="button" :aria-label="`${label}: ${what}`" :disabled="disabled" @click="copy">
    <CheckIcon v-if="copied" :size="14" aria-hidden="true" />
    <CopyIcon v-else :size="14" aria-hidden="true" />
    {{ copied ? 'Copied' : label }}
  </button>
  <span class="sr-only" role="status">{{ copied ? 'Copied' : '' }}</span>
  <ReportDialog
    v-if="failed"
    title="Copy it yourself"
    description="The browser did not allow this page to copy. Select the text and copy it."
    @close="failed = false"
  >
    <textarea
      readonly
      autofocus
      rows="6"
      :aria-label="what"
      :value="text"
      @focus="($event.target as HTMLTextAreaElement).select()"
    />
  </ReportDialog>
</template>

<style scoped>
.copy {
  flex: none;
  min-height: 30px;
  padding: 4px 9px;
}
textarea {
  width: 100%;
  padding: 8px 10px;
  border: 1px solid var(--line-strong);
  border-radius: 6px;
  font-family: var(--mono);
  font-size: 12px;
}
</style>
