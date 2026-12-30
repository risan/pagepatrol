import { expect, it } from 'vitest';
import { dayMarks, formatLength, formatUptime, marksLabel } from './uptime';

it('never rounds downtime away', () => {
  expect([1, 0.999999, 0.9995, 0.5, 0, null].map(formatUptime)).toEqual([
    '100%',
    '99.99%',
    '99.95%',
    '50.00%',
    '0.00%',
    '—',
  ]);
});

it('names the length of an outage in at most two units', () => {
  const minute = 60_000;

  expect([0, 13, 60, 125, 1440, 3 * 1440 + 245].map((minutes) => formatLength(minutes * minute))).toEqual([
    '1m',
    '13m',
    '1h',
    '2h 5m',
    '1d',
    '3d 4h',
  ]);
});

it('has a mark for each day, also without checks', () => {
  const today = 20_800;
  const marks = dayMarks(
    [
      { day: today - 3, up: 1, down: 3, up_ms: 100 },
      { day: today - 2, up: 1000, down: 440, up_ms: 100_000 },
      { day: today - 1, up: 1427, down: 13, up_ms: 285_400 },
      { day: today, up: 10, down: 0, up_ms: 1005 },
    ],
    today,
    '90d',
  );

  expect(marks).toHaveLength(90);
  expect(marks.slice(-4).map(({ state }) => state)).toEqual(['some', 'bad', 'some', 'good']);
  expect(marks.at(-2)!.text).toBe('Dec 12: 99.09% up, down for about 13m, 200 ms on average');
  expect(marks.at(-1)!.text).toBe('Dec 13: no downtime, 101 ms on average');
  expect(marksLabel(marks, '90d')).toBe('Last 90 days: 3 days with downtime');

  const weeks = dayMarks([{ day: today - 13, up: 10_000, down: 80, up_ms: 1_000_000 }], today, '12mo');

  expect(weeks).toHaveLength(52);
  expect(weeks.slice(-2).map(({ state }) => state)).toEqual(['bad', 'none']);
  expect(weeks.at(-2)!.text).toBe('Nov 30 – Dec 6: 99.20% up, down for about 1h 20m, 100 ms on average');
  expect(marksLabel(weeks, '12mo')).toBe('Last 12 months: 1 week with downtime');
});
