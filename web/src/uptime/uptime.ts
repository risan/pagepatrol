import { countOf, formatNumber, formatUtcDay } from '../format';
import type { CheckedDay } from './types';

/** More failed checks make a mark red: that is over an hour of downtime, with one check a minute. */
const BAD = 60;

export interface DayMark {
  day: number;
  state: 'none' | 'good' | 'some' | 'bad';
  text: string;
}

/** Takes 0 to 1. Always rounds down, so that 100% means without any downtime. */
export function formatUptime(share: unknown): string {
  if (typeof share !== 'number') {
    return '—';
  }

  // The small addition is for 0.9995, which is a little less than that in binary.
  const percent = Math.floor(share * 10_000 + 1e-6) / 100;

  return `${percent === 100 ? '100' : percent.toFixed(2)}%`;
}

export function formatMs(ms: unknown): string {
  return typeof ms === 'number' ? `${formatNumber(ms)} ms` : '—';
}

/** Such as "13m", "2h 5m" and "3d 4h". */
export function formatLength(ms: number): string {
  const minutes = Math.max(1, Math.floor(ms / 60_000));
  const hours = Math.floor(minutes / 60);
  const days = Math.floor(hours / 24);

  if (days > 0) {
    return hours % 24 ? `${days}d ${hours % 24}h` : `${days}d`;
  }

  if (hours > 0) {
    return minutes % 60 ? `${hours}h ${minutes % 60}m` : `${hours}h`;
  }

  return `${minutes}m`;
}

/** The periods that the page can show, with a mark for each day or for each week. */
export const PERIODS = {
  '90d': { name: '90 days', marks: 90, days: 1 },
  '12mo': { name: '12 months', marks: 52, days: 7 },
};
export type Period = keyof typeof PERIODS;

/** One mark for each day or week of the period, oldest first, also for those without checks. */
export function dayMarks(checked: CheckedDay[], today: number, period: Period): DayMark[] {
  const { marks, days } = PERIODS[period];
  const known = new Map(checked.map((day) => [day.day, day]));

  return Array.from({ length: marks }, (_, index) => {
    const day = today + 1 - (marks - index) * days;
    const date = days === 1 ? formatUtcDay(day) : `${formatUtcDay(day)} – ${formatUtcDay(day + days - 1)}`;
    const { up, down, up_ms } = known.get(day) ?? { up: 0, down: 0, up_ms: 0 };

    if (up + down === 0) {
      return { day, state: 'none', text: `${date}: no checks` };
    }

    const speed = up ? `, ${formatMs(Math.round(up_ms / up))} on average` : '';

    if (down === 0) {
      return { day, state: 'good', text: `${date}: no downtime${speed}` };
    }

    const text = `${date}: ${formatUptime(up / (up + down))} up, down for about ${formatLength(down * 60_000)}${speed}`;

    return { day, state: down > BAD ? 'bad' : 'some', text };
  });
}

/** For a screen reader, which cannot see the marks. */
export function marksLabel(marks: DayMark[], period: Period): string {
  const count = marks.filter(({ state }) => state === 'some' || state === 'bad').length;
  const unit = PERIODS[period].days === 1 ? 'day' : 'week';

  return `Last ${PERIODS[period].name}: ${count ? countOf(count, unit) : `no ${unit}s`} with downtime`;
}
