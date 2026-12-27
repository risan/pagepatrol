<script setup lang="ts">
import { computed } from 'vue';
import { ChevronLeftIcon, ChevronRightIcon } from '@lucide/vue';
import SelectMenu from './SelectMenu.vue';

const props = defineProps<{
  total: number;
  pageIndex: number;
  pageSize: number;
  label: string;
  fixedSize?: boolean;
}>();

const emit = defineEmits<{
  'update:pageIndex': [pageIndex: number];
  'update:pageSize': [pageSize: number];
}>();

const sizes = [10, 20, 50].map((size) => ({ value: String(size), label: `${size} rows` }));

const pageCount = computed(() => Math.max(1, Math.ceil(props.total / props.pageSize)));
const rangeStart = computed(() => (props.total === 0 ? 0 : props.pageIndex * props.pageSize + 1));
const rangeEnd = computed(() => Math.min((props.pageIndex + 1) * props.pageSize, props.total));
const canGoBack = computed(() => props.pageIndex > 0);
const canGoForward = computed(() => props.pageIndex + 1 < pageCount.value);

function updatePageSize(value: string): void {
  const nextPageSize = Number(value);
  if (!Number.isSafeInteger(nextPageSize) || nextPageSize <= 0 || nextPageSize === props.pageSize) {
    return;
  }

  emit('update:pageSize', nextPageSize);
  emit('update:pageIndex', 0);
}

function previousPage(): void {
  if (canGoBack.value) {
    emit('update:pageIndex', props.pageIndex - 1);
  }
}

function nextPage(): void {
  if (canGoForward.value) {
    emit('update:pageIndex', props.pageIndex + 1);
  }
}
</script>

<template>
  <div v-if="total > (fixedSize ? pageSize : 10)" class="grid-pager">
    <span class="grid-pager-range" aria-live="polite" aria-atomic="true">
      {{ rangeStart }}–{{ rangeEnd }} of {{ total }}
    </span>

    <div class="grid-pager-controls">
      <SelectMenu
        v-if="!fixedSize"
        :model-value="String(pageSize)"
        :label="`Rows per page for ${label}`"
        :options="sizes"
        align="end"
        @update:model-value="updatePageSize"
      />

      <button
        class="grid-pager-button"
        type="button"
        :disabled="!canGoBack"
        :aria-label="`Previous ${label} page`"
        @click="previousPage"
      >
        <ChevronLeftIcon class="size-4" aria-hidden="true" />
      </button>
      <button
        class="grid-pager-button"
        type="button"
        :disabled="!canGoForward"
        :aria-label="`Next ${label} page`"
        @click="nextPage"
      >
        <ChevronRightIcon class="size-4" aria-hidden="true" />
      </button>
    </div>
  </div>
</template>

<style scoped>
.grid-pager {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  min-width: 0;
  color: var(--muted);
  font-size: 0.75rem;
  font-variant-numeric: tabular-nums;
}

.grid-pager-range {
  white-space: nowrap;
}

.grid-pager-controls {
  display: inline-flex;
  align-items: center;
  gap: 0.35rem;
}

.grid-pager-button {
  display: inline-grid;
  width: 1.9rem;
  height: 1.9rem;
  place-items: center;
  padding: 0;
  border: 1px solid var(--line);
  border-radius: 5px;
  background: var(--panel);
  color: var(--ink);
  cursor: pointer;
}

.grid-pager-button:hover:not(:disabled) {
  border-color: var(--line-strong);
  background: var(--accent-wash);
  color: var(--accent);
}

.grid-pager-button:disabled {
  color: var(--subtle);
  cursor: default;
  opacity: 0.55;
}

@media (max-width: 420px) {
  .grid-pager {
    gap: 0.4rem;
  }

  .grid-pager-controls {
    gap: 0.25rem;
  }
}
</style>
