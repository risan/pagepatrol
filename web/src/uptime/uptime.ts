import { countOf, formatNumber, formatUtcDay } from '../format';
import type { CheckedDay } from './types';

export const SHOWN_DAYS = 90;
/** Below this share of good checks, a day is a bad one: more than an hour of downtime. */
const BAD_DAY = 0.95;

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

/** One mark for each of the last days, oldest first, also for days without checks. */
export function dayMarks(days: CheckedDay[], today: number): DayMark[] {
  const known = new Map(days.map((day) => [day.day, day]));

  return Array.from({ length: SHOWN_DAYS }, (_, index) => {
    const day = today - SHOWN_DAYS + 1 + index;
    const date = formatUtcDay(day);
    const { up, down, up_ms } = known.get(day) ?? { up: 0, down: 0, up_ms: 0 };
    const share = up / (up + down);

    if (up + down === 0) {
      return { day, state: 'none', text: `${date}: no checks` };
    }

    const speed = up ? `, ${formatMs(Math.round(up_ms / up))} on average` : '';

    if (down === 0) {
      return { day, state: 'good', text: `${date}: no downtime${speed}` };
    }

    // There is one check a minute.
    const text = `${date}: ${formatUptime(share)} up, down for about ${formatLength(down * 60_000)}${speed}`;

    return { day, state: share < BAD_DAY ? 'bad' : 'some', text };
  });
}

/** For a screen reader, which cannot see the marks. */
export function marksLabel(marks: DayMark[]): string {
  const days = marks.filter(({ state }) => state === 'some' || state === 'bad').length;

  return `Last ${SHOWN_DAYS} days: ${days ? countOf(days, 'day') : 'no days'} with downtime`;
}
