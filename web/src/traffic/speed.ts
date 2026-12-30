import type { SpeedMetric } from '../shared/types';

export type Rating = 'good' | 'fair' | 'poor';

interface Metric {
  label: string;
  /** The value is good up to the first limit, and poor above the second one. These are the limits of Google. */
  limits: [number, number];
  /** What the shown text is rounded to. The rating follows the text, so that "2.5 s" is always good. */
  step: number;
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
    step: 100,
    format: formatter((ms) => `${(ms / 1000).toFixed(1)} s`),
    help: 'How long it takes until the largest text or picture shows. Good is 2.5 seconds or less. Google calls it LCP.',
  },
  inp: {
    label: 'Click response',
    limits: [200, 500],
    step: 1,
    format: formatter((ms) => `${Math.round(ms)} ms`),
    help: 'How long the page takes to react to a click, a tap or a key. Good is 200 ms or less. Google calls it INP.',
  },
  cls: {
    label: 'Page jumps',
    limits: [0.1, 0.25],
    step: 0.01,
    format: formatter((value) => value.toFixed(2)),
    help: 'How much the page moves by itself, such as when a picture loads late. Good is 0.1 or less. Google calls it CLS. Safari and Firefox do not measure it.',
  },
};

export const speedKeys = Object.keys(speedMetrics) as SpeedMetric[];

export function rate(metric: SpeedMetric, value: number | null): Rating | null {
  if (value === null) {
    return null;
  }

  const { limits, step } = speedMetrics[metric];
  const [shown, good, poor] = [value, ...limits].map((number) => Math.round(number / step));

  return shown <= good ? 'good' : shown <= poor ? 'fair' : 'poor';
}
