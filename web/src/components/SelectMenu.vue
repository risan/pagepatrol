<script setup lang="ts">
import { ChevronDownIcon } from '@lucide/vue';
import {
  SelectContent,
  SelectItem,
  SelectItemText,
  SelectPortal,
  SelectRoot,
  SelectTrigger,
  SelectValue,
  SelectViewport,
} from 'reka-ui';

defineProps<{
  label: string;
  options: { value: string; label: string }[];
  align?: 'start' | 'end';
}>();
const value = defineModel<string>({ required: true });
</script>

<template>
  <SelectRoot v-model="value">
    <SelectTrigger class="select-trigger" :aria-label="label">
      <span class="select-value"><SelectValue /></span>
      <ChevronDownIcon class="size-3.5 shrink-0" aria-hidden="true" />
    </SelectTrigger>
    <SelectPortal>
      <SelectContent class="menu" position="popper" :side-offset="5" :align="align ?? 'start'">
        <SelectViewport class="select-viewport">
          <SelectItem v-for="option in options" :key="option.value" :value="option.value" class="menu-item">
            <SelectItemText>{{ option.label }}</SelectItemText>
          </SelectItem>
        </SelectViewport>
      </SelectContent>
    </SelectPortal>
  </SelectRoot>
</template>

<style scoped>
.select-trigger {
  display: inline-flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.35rem;
  min-width: 4rem;
  max-width: 12rem;
  height: 1.9rem;
  padding: 0 0.45rem;
  border: 1px solid var(--line);
  border-radius: 5px;
  background: var(--panel);
  color: var(--ink);
  font: inherit;
  font-size: 0.75rem;
  font-variant-numeric: tabular-nums;
  cursor: pointer;
}

.select-trigger:hover,
.select-trigger[data-state='open'] {
  border-color: var(--line-strong);
}

.select-value {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

:global(.select-viewport) {
  max-height: 300px;
}
</style>
