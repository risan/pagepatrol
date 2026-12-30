// @vitest-environment happy-dom
import { expect, it } from 'vitest';
import { TooltipProvider } from 'reka-ui';
import { createApp, h, nextTick } from 'vue';
import DailyChart from './DailyChart.vue';

it('shows the bar that was tapped, also after the finger is gone', async () => {
  const props = { title: 'Events', help: '', daily: [], today: 20_800, days: 7 };
  const app = createApp(() => h(TooltipProvider, () => h(DailyChart, props)));
  app.mount(document.body);
  const chart = document.querySelector<SVGElement>('svg[role="group"]')!;
  const day = () => document.querySelector('[role="tooltip"] span')?.textContent;
  const leave = (pointerType: string) => chart.dispatchEvent(new PointerEvent('pointerleave', { pointerType }));

  // A tap: the finger enters the bar, the chart gets the focus, and the finger leaves.
  chart.querySelectorAll('g:has(.bar)')[1].dispatchEvent(new PointerEvent('pointerenter'));
  chart.focus();
  leave('touch');
  await nextTick();
  expect(day()).toBe('Tue, Dec 8');

  leave('mouse');
  await nextTick();
  expect(day()).toBeUndefined();
  app.unmount();
});
