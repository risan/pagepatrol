<script setup lang="ts">
import { nextTick, ref, shallowRef } from 'vue';
import { RouterLink, useRoute } from 'vue-router';
import { CalendarDaysIcon, CheckIcon, ChevronDownIcon } from '@lucide/vue';
import { PopoverRoot, PopoverTrigger, PopoverContent, PopoverPortal } from 'reka-ui';
import { patchQuery } from '../dashboard-data';
import { capitalize, PERIOD_WORDS } from '../format';
import type { Breakdown, Period } from '../shared/types';
import PartStatus from './PartStatus.vue';

type Dates = { from: string; to: string; period: 'custom'; back: null };

defineProps<{
  periods: Period[];
  current: Period;
  /** The dates of the period, once they are known. */
  range?: string;
  /** The report is about an earlier period, so only its dates name it. */
  past?: boolean;
  /** For a report that can have dates of its own: the calendar starts from the dates of this one. */
  data?: Breakdown | null;
}>();
const emit = defineEmits<{ apply: [dates: Dates] }>();
const route = useRoute();
const open = ref(false);
const content = ref<HTMLElement>();
/** Loaded when somebody asks for it. */
const calendar = shallowRef<typeof import('../traffic/CalendarPicker.vue').default>();
const failure = ref<Error>();
let request = 0;

function toggle(show: boolean): void {
  open.value = show;
  calendar.value = undefined;
  failure.value = undefined;
  request++;
}

async function showCalendar(): Promise<void> {
  const asked = ++request;

  try {
    const { default: loaded } = await import('../traffic/CalendarPicker.vue');

    // The menu can be closed by now, or open again.
    if (asked === request) {
      calendar.value = loaded;
    }
  } catch (error) {
    if (asked === request) {
      failure.value = error as Error;
    }
  }

  if (asked === request) {
    await nextTick();
    // The button that had the focus is gone.
    content.value?.querySelector<HTMLElement>('button:not(:disabled)')?.focus();
  }
}

function apply(dates: Dates): void {
  emit('apply', dates);
  toggle(false);
}
</script>

<template>
  <PopoverRoot :open="open" @update:open="toggle">
    <PopoverTrigger class="period-button" title="Change the period">
      <CalendarDaysIcon :size="15" aria-hidden="true" />
      <span class="period-text" aria-live="polite">
        <strong v-if="!range || (!past && current !== 'custom')">{{
          past ? 'Earlier dates' : capitalize(PERIOD_WORDS[current].now)
        }}</strong>
        <span v-if="range">{{ range }}</span>
      </span>
      <ChevronDownIcon :size="15" aria-hidden="true" />
    </PopoverTrigger>
    <PopoverPortal>
      <PopoverContent
        class="period-popover"
        aria-label="Report period"
        align="start"
        :side-offset="7"
        :collision-padding="8"
      >
        <div ref="content">
          <component
            :is="calendar"
            v-if="calendar"
            :data="data ?? null"
            :selected="current === 'custom'"
            @apply="apply"
            @cancel="toggle(false)"
          />
          <PartStatus v-else-if="failure" :error="failure" />
          <nav v-else aria-label="Report period">
            <RouterLink
              v-for="period in periods"
              :key="period"
              class="period-choice"
              :to="{ query: patchQuery(route.query, { period, days: null, from: null, to: null, back: null }) }"
              :aria-current="current === period && !past ? 'page' : undefined"
              @click="toggle(false)"
            >
              {{ capitalize(PERIOD_WORDS[period].now) }}
              <CheckIcon v-if="current === period && !past" :size="15" aria-hidden="true" />
            </RouterLink>
            <button
              v-if="data !== undefined"
              class="period-choice"
              type="button"
              :aria-pressed="current === 'custom'"
              @click="showCalendar"
            >
              Custom dates
              <CheckIcon v-if="current === 'custom'" :size="15" aria-hidden="true" />
            </button>
          </nav>
        </div>
      </PopoverContent>
    </PopoverPortal>
  </PopoverRoot>
</template>

<style scoped>
.period-button {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 7px;
  min-width: 0;
  height: var(--toolbar-height);
  padding: 4px 10px;
  border: 1px solid var(--line-strong);
  border-radius: 7px;
  background: var(--panel);
  color: var(--ink);
  font-size: 13px;
  line-height: 1.2;
  white-space: nowrap;
  cursor: pointer;
}
.period-button:hover,
.period-button[data-state='open'] {
  background: var(--accent-wash);
  color: var(--accent-dark);
}
.period-button > svg {
  flex: none;
}
.period-text {
  display: inline-flex;
  gap: 8px;
  min-width: 0;
}
.period-text strong {
  font-weight: 600;
}
.period-text strong + span {
  color: var(--muted);
}
:global(.period-popover) {
  z-index: 50;
  width: min(278px, calc(100vw - 16px));
  max-height: var(--reka-popover-content-available-height);
  overflow-y: auto;
  background: white;
  padding: 8px;
  border: 1px solid var(--line);
  border-radius: 10px;
  box-shadow:
    0 8px 28px rgb(19 34 56 / 14%),
    var(--shadow);
  font-size: 12px;
}
:global(.period-popover:has(nav)) {
  width: 200px;
}
.period-choice {
  display: flex;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  min-height: 34px;
  padding: 5px 10px;
  border-radius: 6px;
  color: var(--ink);
  font-size: 13px;
  text-align: left;
  text-decoration: none;
  cursor: pointer;
}
.period-choice:hover {
  background: var(--accent-wash);
}
.period-choice:is([aria-current='page'], [aria-pressed='true']) {
  color: var(--accent-dark);
  font-weight: 600;
}
button.period-choice {
  margin-top: 5px;
  border-top: 1px solid var(--line);
  border-radius: 0 0 6px 6px;
}
@media (max-width: 1100px) {
  .period-text strong + span {
    display: none;
  }
}
@media (max-width: 899px) {
  /* Dates in two years can need two lines. */
  .period-button {
    flex: 1;
    height: auto;
    min-height: var(--toolbar-height);
    white-space: normal;
  }
}
</style>
