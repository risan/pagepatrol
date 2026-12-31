<script setup lang="ts">
import { computed, nextTick, ref } from 'vue';
import { heatLevel, type HeatmapGrid } from '../chart-logic';
import { countOf } from '../format';

/** A component of its own, so that moving over the cells renders only the grid. */
const props = defineProps<{ heatmap: HeatmapGrid; label: string }>();

const days = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'];
const dayShort = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
const table = ref<HTMLTableElement>();
const activeCell = ref({ day: 0, hour: 0 });
/** One tooltip for all cells, above the one that the pointer or the focus is on. */
const tooltip = ref<{ day: number; hour: number; left: number; top: number }>();
const peak = computed(() => {
  const busiest = props.heatmap.peak;

  return busiest
    ? `Busiest hour: ${dayShort[busiest.day]} ${clock(busiest.hour)}, ${countOf(busiest.views, 'view')}`
    : '';
});
const activeLabel = computed(() => cellLabel(activeCell.value.day, activeCell.value.hour));

function clock(hour: number): string {
  return `${String(hour % 24).padStart(2, '0')}:00`;
}

function views(day: number, hour: number): number {
  return props.heatmap.rows[day][hour];
}

function cellLabel(day: number, hour: number): string {
  return `${days[day]}, ${clock(hour)} to ${clock(hour + 1)}, ${countOf(views(day, hour), 'page view')}`;
}

function activate(event: Event, day: number, hour: number): void {
  const cell = event.currentTarget as HTMLElement;
  const width = table.value!.offsetWidth;
  // Half of the widest tooltip, which must stay inside the panel.
  const half = Math.min(120, width / 2);
  const center = cell.offsetLeft + cell.offsetWidth / 2;

  activeCell.value = { day, hour };
  tooltip.value = { day, hour, left: Math.min(width - half, Math.max(half, center)), top: cell.offsetTop };
}

function hide(): void {
  tooltip.value = undefined;
}

/** A finger leaves as soon as it is lifted, and the tooltip of the tapped cell must stay. */
function onPointerLeave(event: PointerEvent): void {
  if (event.pointerType !== 'touch') {
    hide();
  }
}

function onKeydown(event: KeyboardEvent, day: number, hour: number): void {
  if (event.key === 'Escape') {
    hide();
    return;
  }

  const next = { day, hour };

  if (event.key === 'ArrowRight') {
    next.hour = (hour + 1) % 24;

    if (next.hour === 0) {
      next.day = (day + 1) % 7;
    }
  } else if (event.key === 'ArrowLeft') {
    next.hour = (hour + 23) % 24;

    if (next.hour === 23) {
      next.day = (day + 6) % 7;
    }
  } else if (event.key === 'ArrowDown') {
    next.day = (day + 1) % 7;
  } else if (event.key === 'ArrowUp') {
    next.day = (day + 6) % 7;
  } else if (event.key === 'Home') {
    next.hour = 0;
  } else if (event.key === 'End') {
    next.hour = 23;
  } else {
    return;
  }

  event.preventDefault();
  activeCell.value = next;
  void nextTick(() => {
    table.value?.querySelector<HTMLElement>(`[data-heat-cell="${next.day}-${next.hour}"]`)?.focus();
  });
}
</script>

<template>
  <div class="heatmap-content">
    <div class="heatmap-frame">
      <table ref="table" class="heatmap-table" role="grid" :aria-label="label" @pointerleave="onPointerLeave">
        <thead>
          <tr role="row">
            <th scope="col" role="columnheader" class="heatmap-day-heading">Day</th>
            <th v-for="hour in 24" :key="hour" scope="col" role="columnheader" class="heatmap-hour-heading">
              {{ String(hour - 1).padStart(2, '0') }}
            </th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="(row, day) in heatmap.rows" :key="day" role="row">
            <th scope="row" role="rowheader" class="heatmap-day-heading heatmap-row-heading">{{ dayShort[day] }}</th>
            <td
              v-for="(count, hour) in row"
              :key="hour"
              role="gridcell"
              :data-heat-cell="`${day}-${hour}`"
              :tabindex="activeCell.day === day && activeCell.hour === hour ? 0 : -1"
              :aria-label="cellLabel(day, hour)"
              class="heatmap-cell"
              @focus="activate($event, day, hour)"
              @blur="hide"
              @pointerenter="activate($event, day, hour)"
              @keydown="onKeydown($event, day, hour)"
            >
              <span
                class="heatmap-cell-fill"
                :class="`heat-level-${heatLevel(count, heatmap.percentileMax)}`"
                aria-hidden="true"
              />
            </td>
          </tr>
        </tbody>
      </table>
      <div
        v-if="tooltip"
        class="heatmap-tooltip"
        aria-hidden="true"
        :style="{ left: `${tooltip.left}px`, top: `${tooltip.top}px` }"
      >
        {{ days[tooltip.day] }}, {{ clock(tooltip.hour) }}–{{ clock(tooltip.hour + 1) }} ·
        {{ countOf(views(tooltip.day, tooltip.hour), 'view') }}
      </div>
    </div>
    <div class="heatmap-footer">
      <p class="heatmap-peak">{{ peak }}</p>
      <div class="heatmap-legend" aria-hidden="true">
        <span>Fewer</span>
        <span v-for="level in 5" :key="level" class="heatmap-legend-swatch" :class="`heat-level-${level}`" />
        <span>More</span>
      </div>
    </div>
    <p class="sr-only" aria-live="polite">{{ activeLabel }}</p>
  </div>
</template>

<style scoped>
.heatmap-content {
  container-type: inline-size;
  min-width: 0;
}

.heatmap-table {
  width: 100%;
  table-layout: fixed;
  border-collapse: separate;
  padding: 0;
  text-align: center;
  font-size: 11px;
}

.heatmap-day-heading {
  width: 32px;
  padding: 1px;
  color: var(--muted);
  text-align: left;
  font-weight: 550;
}

.heatmap-row-heading {
  color: var(--ink);
}

.heatmap-hour-heading {
  min-width: 0;
  padding: 6px 1px;
  color: var(--muted);
  font-weight: 500;
}

.heatmap-cell {
  width: 100%;
  height: 19px;
  min-width: 0;
  padding: 0;
  border: 0;
  border-radius: 5px;
  background: transparent;
  cursor: default;
  outline: none;
}

.heatmap-cell:hover,
.heatmap-cell:focus-visible {
  outline: 2px solid var(--accent-dark);
  outline-offset: 1px;
}

.heatmap-cell-fill {
  display: block;
  width: 100%;
  height: 19px;
  border-radius: 2px;
}

.heatmap-footer {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-top: 8px;
  color: var(--muted);
  font-size: 11px;
}

.heatmap-peak {
  margin: 0;
  color: var(--ink);
  font-weight: 550;
}

.heatmap-legend {
  display: inline-flex;
  align-items: center;
  gap: 5px;
}

.heatmap-legend-swatch {
  width: 11px;
  height: 11px;
  border-radius: 2px;
}

.heatmap-frame {
  position: relative;
}

.heatmap-tooltip {
  position: absolute;
  z-index: 2;
  width: max-content;
  max-width: 240px;
  padding: 6px 10px;
  border: 1px solid var(--line);
  border-radius: 8px;
  background: var(--panel);
  box-shadow: 0 3px 9px rgb(19 34 56 / 10%);
  font-size: 12px;
  line-height: 1.45;
  text-align: center;
  text-wrap: balance;
  pointer-events: none;
  transform: translate(-50%, calc(-100% - 6px));
}

.heat-level-0 {
  background: var(--canvas);
}

/* 10, 20, 35 and 55% of the coral on white: Chrome before 111 has no color-mix. */
.heat-level-1 {
  background: #fef1ef;
}

.heat-level-2 {
  background: #fce2de;
}

.heat-level-3 {
  background: #facdc5;
}

.heat-level-4 {
  background: #f7b0a4;
}

.heat-level-5 {
  background: var(--chart);
}

/* The whole day fits on a phone, with a label for every third hour. Chrome before 105 has no container queries, so it
   always gets these. */
.heatmap-table {
  border-spacing: 1px;
}

.heatmap-hour-heading:not(:nth-child(3n + 2)) {
  color: transparent;
}

@container (width >= 460px) {
  .heatmap-table {
    border-spacing: 2px;
  }

  .heatmap-hour-heading:not(:nth-child(3n + 2)) {
    color: var(--muted);
  }
}
</style>
