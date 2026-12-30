import type { SpeedMetric } from '../shared/types';

export type Rating = 'good' | 'fair' | 'poor';

interface Metric {
  label: string;
  /** The value is good up to the first limit, and poor above the second one. These are the limits of Google. */
  limits: [number, number];
  /** Rounded up, so that a value above a limit never looks like the limit. */
  format: (value: unknown) => string;
  help: string;
}

function formatter(text: (value: number) => string): (value: unknown) => string {
  return (value) => (typeof value === 'number' ? text(value) : '—');
}

export const speedMetrics: Record<SpeedMetric, Metric> = {
  lcp: {
    label: 'Main content',
    limits: [2500, 4000],
    format: formatter((ms) => `${(Math.ceil(ms / 100) / 10).toFixed(1)} s`),
    help: 'How long it takes until the largest text or picture shows. Good is 2.5 seconds or less. Google calls it LCP.',
  },
  inp: {
    label: 'Click response',
    limits: [200, 500],
    format: formatter((ms) => `${ms} ms`),
    help: 'How long the page takes to react to a click, a tap or a key. Good is 200 ms or less. Google calls it INP.',
  },
  cls: {
    label: 'Page jumps',
    limits: [0.1, 0.25],
    format: formatter((value) => (Math.ceil(Math.round(value * 1000) / 10) / 100).toFixed(2)),
    help: 'How much the page moves by itself, such as when a picture loads late. Good is 0.1 or less. Google calls it CLS. Safari and Firefox do not measure it.',
  },
};

export const speedKeys = Object.keys(speedMetrics) as SpeedMetric[];

export function rate(metric: SpeedMetric, value: number | null): Rating | null {
  if (value === null) {
    return null;
  }

  const [good, poor] = speedMetrics[metric].limits;

  return value <= good ? 'good' : value <= poor ? 'fair' : 'poor';
}
