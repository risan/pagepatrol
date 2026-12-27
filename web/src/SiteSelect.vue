<script setup lang="ts">
import { computed } from 'vue';
import { CheckIcon, ChevronDownIcon } from '@lucide/vue';
import {
  SelectContent,
  SelectIcon,
  SelectItem,
  SelectItemIndicator,
  SelectItemText,
  SelectPortal,
  SelectRoot,
  SelectTrigger,
  SelectViewport,
} from 'reka-ui';
import { ALL_SITES } from './shared/all-sites';
import type { Entry } from './workspace';

const props = defineProps<{
  entries: Entry[];
  /** Null when there is no choice for all of them together. */
  allLabel: string | null;
  modelValue: string | null;
}>();

const emit = defineEmits<{
  select: [id: string];
}>();

const options = computed(() => [
  ...(props.allLabel ? [{ id: ALL_SITES, name: 'All projects', detail: props.allLabel }] : []),
  ...props.entries.map((entry) => ({
    id: entry.id,
    name: entry.name,
    detail: entry.site?.domain ?? entry.project?.address ?? '',
  })),
]);
const selected = computed(() => options.value.find((option) => option.id === props.modelValue) ?? null);

function update(id: string | undefined) {
  if (id) {
    emit('select', id);
  }
}
</script>

<template>
  <SelectRoot :model-value="modelValue ?? undefined" @update:model-value="update">
    <SelectTrigger class="site-select-trigger" aria-label="Choose a site or an app">
      <span class="site-select-trigger-copy">
        <span class="site-select-name">{{ selected?.name ?? 'Choose a site' }}</span>
        <span v-if="selected?.detail && selected.detail !== selected.name" class="site-select-domain">{{
          selected.detail
        }}</span>
      </span>
      <SelectIcon class="site-select-chevron">
        <ChevronDownIcon class="icon-16" aria-hidden="true" />
      </SelectIcon>
    </SelectTrigger>
    <SelectPortal>
      <SelectContent class="site-select-content" position="popper" :side-offset="6" align="start">
        <SelectViewport class="site-select-viewport">
          <SelectItem v-for="option in options" :key="option.id" :value="option.id" class="site-select-item">
            <SelectItemText as="div" class="site-select-item-copy">
              <span class="site-select-item-name">{{ option.name }}</span>
              <span class="site-select-item-domain">{{ option.detail || 'App without a website' }}</span>
            </SelectItemText>
            <SelectItemIndicator class="site-select-check">
              <CheckIcon class="icon-16" aria-hidden="true" />
            </SelectItemIndicator>
          </SelectItem>
        </SelectViewport>
      </SelectContent>
    </SelectPortal>
  </SelectRoot>
</template>
