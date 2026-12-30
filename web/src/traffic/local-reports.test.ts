// @vitest-environment happy-dom
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { useLocalList, validNote, validPage } from './local-reports';

const notes = 'pagepatrol:notes:v1:["a.com"]';
const recent = 'pagepatrol:recent:v1:["a.com"]';
const note = { date: '2026-12-01', text: 'Launch' };

beforeEach(() => localStorage.clear());
afterEach(() => vi.restoreAllMocks());

it('saves on a page without locks, such as one on plain http', async () => {
  vi.spyOn(navigator, 'locks', 'get').mockReturnValue(undefined as unknown as LockManager);
  const list = useLocalList('notes', 'a.com', validNote);
  expect(await list.save((current) => [...current, note])).toBe(true);
  expect([list.items.value, JSON.parse(localStorage.getItem(notes)!), list.error.value]).toEqual([[note], [note], '']);
});

it('drops stored entries that it cannot use, and keeps the rest', async () => {
  localStorage.setItem(notes, JSON.stringify([note, { date: 'soon', text: 'x' }, null]));
  const list = useLocalList('notes', 'a.com', validNote);
  expect([list.items.value, list.error.value]).toEqual([[note], '']);

  localStorage.setItem(notes, 'not json');
  expect(await list.save((current) => [...current, note])).toBe(true);
  expect(list.items.value).toEqual([note]);

  const pages = Array.from({ length: 10 }, (_, index) => ({ slug: `page-${index}`, path: `/page-${index}` }));
  localStorage.setItem(recent, JSON.stringify([pages[0], ...pages]));
  expect(useLocalList('recent', 'a.com', validPage).items.value).toEqual(pages.slice(0, 8));
});
