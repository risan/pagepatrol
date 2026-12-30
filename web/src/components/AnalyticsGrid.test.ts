// @vitest-environment happy-dom
import { expect, it, vi } from 'vitest';
import { createApp, h, nextTick, shallowRef } from 'vue';
import { type } from '../testing/dom';
import AnalyticsGrid from './AnalyticsGrid.vue';

it('leaves a space that was typed while the server searches for the words before it', async () => {
  const search = shallowRef('');
  const change = vi.fn();
  const app = createApp(() =>
    h(AnalyticsGrid, {
      rows: [],
      columns: [],
      label: 'Events',
      emptyText: 'Nothing',
      remote: { total: 0, pageIndex: 0, search: search.value, sort: { id: 'count', desc: true } },
      onChange: change,
    }),
  );
  vi.useFakeTimers();
  app.mount(document.body);
  const input = document.querySelector<HTMLInputElement>('input[type="search"]')!;

  type(input, 'cannot ');
  await vi.advanceTimersByTimeAsync(1000);
  expect(change).toHaveBeenCalledWith({ search: 'cannot', pageIndex: 0 });
  // What the address says then.
  search.value = 'cannot';
  await nextTick();
  expect(input.value).toBe('cannot ');

  // A change from elsewhere, such as the back button, still shows.
  search.value = 'disk';
  await nextTick();
  expect(input.value).toBe('disk');
  app.unmount();
  vi.useRealTimers();
});

it.each([true, false])('stays on its page when the rows refresh by themselves: %s', async (keepPage) => {
  const list = (length: number) => Array.from({ length }, (_, index) => ({ name: `Row ${index + 1}` }));
  const rows = shallowRef(list(25));
  const columns = [{ id: 'name', label: 'Name', value: (row: { name: string }) => row.name }];
  const app = createApp(() =>
    h(AnalyticsGrid<{ name: string }>, { rows: rows.value, columns, label: 'List', emptyText: 'Nothing', keepPage }),
  );
  const has = (name: string) => document.body.textContent!.includes(name);
  app.mount(document.body);
  document.querySelector<HTMLButtonElement>('[aria-label="Next List page"]')!.click();
  await nextTick();
  document.querySelector<HTMLButtonElement>('[aria-label="Next List page"]')!.click();
  await nextTick();
  expect(has('Row 25')).toBe(true);

  rows.value = list(25);
  await nextTick();
  expect(has('Row 25')).toBe(keepPage);

  // The page is gone, so the last one shows.
  rows.value = list(12);
  await nextTick();
  expect(has('Row 12')).toBe(keepPage);
  app.unmount();
});
