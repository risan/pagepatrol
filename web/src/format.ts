import type { Period } from './shared/types';
import type { MetricKind } from './chart-logic';

const numbers = new Intl.NumberFormat('en-US');
const rates = new Intl.NumberFormat('en-US', { style: 'percent', maximumFractionDigits: 1 });
const dates = new Intl.DateTimeFormat('en-US', { dateStyle: 'medium' });
const regions = new Intl.DisplayNames(['en'], { type: 'region' });

export const PERIOD_WORDS: Record<Period, { now: string; before: string }> = {
  '24h': { now: 'last 24 hours', before: 'previous 24 hours' },
  '7d': { now: 'last 7 days', before: 'previous 7 days' },
  '30d': { now: 'last 30 days', before: 'previous 30 days' },
  '90d': { now: 'last 90 days', before: 'previous 90 days' },
  '12mo': { now: 'last 12 months', before: 'previous 12 months' },
  custom: { now: 'selected range', before: 'previous period' },
  all: { now: 'all time', before: 'previous period' },
};

export function capitalize(value: string): string {
  return value.charAt(0).toUpperCase() + value.slice(1);
}

export function formatNumber(value: number): string {
  return numbers.format(value);
}

/** Grid cells can be empty, so this takes any value. */
export function formatDuration(seconds: unknown): string {
  if (typeof seconds !== 'number' || !Number.isFinite(seconds)) {
    return '—';
  }

  const total = Math.round(seconds);
  const minutes = Math.floor(total / 60);
  const rest = total % 60;
  if (minutes === 0) {
    return `${rest}s`;
  }

  return rest === 0 ? `${minutes}m` : `${minutes}m ${String(rest).padStart(2, '0')}s`;
}

/** Takes 0 to 100. Grid cells can be empty, so this takes any value. */
export function formatPercent(percent: unknown): string {
  if (typeof percent !== 'number' || !Number.isFinite(percent)) {
    return '—';
  }

  return percent > 0 && percent < 1 ? '<1%' : `${Math.round(percent)}%`;
}

export function formatShare(part: number, whole: number): string {
  return whole > 0 ? formatPercent((part / whole) * 100) : '0%';
}

/** Takes 0 to 1. Grid cells can be empty, so this takes any value. */
export function formatRate(rate: unknown): string {
  return typeof rate === 'number' && Number.isFinite(rate) ? rates.format(rate) : '—';
}

export function formatMetric(kind: MetricKind, value: number | null | undefined): string {
  if (typeof value !== 'number' || !Number.isFinite(value)) {
    return '—';
  }

  if (kind === 'percent') {
    return `${Math.round(value * 100)}%`;
  }

  if (kind === 'duration') {
    return formatDuration(value);
  }

  return kind === 'decimal' ? value.toFixed(1) : formatNumber(Math.round(value));
}

/** The local day of a UTC time from the database, such as `2026-12-25 18:30:00`. */
export function formatDate(value: unknown): string {
  const time = typeof value === 'string' ? Date.parse(`${value.replace(' ', 'T')}Z`) : NaN;
  return Number.isNaN(time) ? '—' : dates.format(time);
}

/** A local day, such as `2026-12-25`. */
export function formatDay(day: string): string {
  return dates.format(new Date(`${day}T00:00`));
}

export function countryName(code: string): string {
  const normalized = code.trim().toUpperCase();
  if (normalized === 'T1') {
    return 'Tor network';
  }

  if (/^[A-Z]{2}$/.test(normalized)) {
    return regions.of(normalized) ?? normalized;
  }

  return normalized === 'UNKNOWN' ? 'Unknown' : code;
}

const times = new Intl.DateTimeFormat('en-US', { dateStyle: 'medium', timeStyle: 'medium' });

/** The local date and time of milliseconds since 1970. */
export function formatTime(time: number): string {
  return times.format(time);
}

const utcDates = new Map<string, Intl.DateTimeFormat>();

/** `toLocaleDateString` makes a new formatter for each call, and the charts format hundreds of dates. */
export function formatUtc(date: Date | number, options: Intl.DateTimeFormatOptions): string {
  const key = JSON.stringify(options);
  let format = utcDates.get(key);

  if (!format) {
    format = new Intl.DateTimeFormat('en-US', { timeZone: 'UTC', ...options });
    utcDates.set(key, format);
  }

  return format.format(date);
}

/** A day in UTC, as the number of days since 1970. */
export function formatUtcDay(day: number, options: Intl.DateTimeFormatOptions = { month: 'short', day: 'numeric' }) {
  return formatUtc(day * 86_400_000, options);
}

export function formatBytes(bytes: number): string {
  const megabytes = bytes / 1024 / 1024;

  return megabytes < 1024 ? `${megabytes.toFixed(megabytes < 10 ? 1 : 0)} MB` : `${(megabytes / 1024).toFixed(1)} GB`;
}

/** Such as "1 event" and "2 events". */
export function countOf(count: number, one: string, many = `${one}s`): string {
  return `${formatNumber(count)} ${count === 1 ? one : many}`;
}
