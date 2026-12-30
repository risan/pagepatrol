<script setup lang="ts">
import { ref, shallowRef } from 'vue';
import { CalendarDaysIcon } from '@lucide/vue';
import { PopoverRoot, PopoverTrigger, PopoverContent, PopoverPortal } from 'reka-ui';
import type { Breakdown } from '../shared/types';

defineProps<{ data: Breakdown | null; selected: boolean; label?: string }>();
const emit = defineEmits<{ apply: [dates: { from: string; to: string; period: 'custom'; back: null }] }>();
const open = ref(false);
/** The calendar is loaded when it is first opened, and there before the popover, which gives it the focus. */
const calendar = shallowRef<typeof import('./CalendarPicker.vue').default>();

async function toggle(show: boolean): Promise<void> {
  if (show) {
    calendar.value ??= (await import('./CalendarPicker.vue')).default;
  }

  open.value = show;
}

function apply(dates: { from: string; to: string; period: 'custom'; back: null }): void {
  emit('apply', dates);
  open.value = false;
}
</script>

<template>
  <PopoverRoot :open="open" @update:open="toggle">
    <PopoverTrigger
      :class="label ? 'date-field' : 'period-tab'"
      :aria-label="label ? 'Change dates, ' + label : 'Custom dates'"
      :aria-current="!label && selected ? 'page' : undefined"
    >
      <CalendarDaysIcon :size="15" aria-hidden="true" /><span :aria-live="label ? 'polite' : undefined">{{
        label || 'Custom'
      }}</span>
    </PopoverTrigger>
    <PopoverPortal>
      <PopoverContent
        class="range-picker"
        aria-label="Custom dates"
        :align="label ? 'start' : 'end'"
        :side-offset="7"
        :collision-padding="8"
      >
        <component :is="calendar" :data="data" :selected="selected" @apply="apply" @cancel="open = false" />
      </PopoverContent>
    </PopoverPortal>
  </PopoverRoot>
</template>

<style scoped>
.period-tab,
.date-field {
  gap: 6px;
}
.date-field {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  height: var(--toolbar-height);
  line-height: 1.2;
  color: var(--ink);
  font-weight: 550;
  padding: 4px 10px;
  background: white;
  cursor: pointer;
  border-block: 1px solid var(--line-strong);
}
.date-field:hover,
.date-field[data-state='open'] {
  background: var(--accent-wash);
  color: var(--accent-dark);
}
:global(.range-picker) {
  z-index: 50;
  width: min(278px, calc(100vw - 16px));
  max-height: var(--reka-popover-content-available-height);
  overflow-y: auto;
  background: white;
  padding: 9px;
  border: 1px solid var(--line);
  border-radius: 9px;
  box-shadow:
    0 8px 28px rgb(19 34 56 / 14%),
    var(--shadow);
  font-size: 12px;
}
@media (max-width: 450px) {
  .period-tab span {
    display: none;
  }
  .date-field {
    flex: 1;
    padding-inline: 4px;
  }
}
@media (max-width: 360px) {
  .date-field svg {
    display: none;
  }
}
</style>
