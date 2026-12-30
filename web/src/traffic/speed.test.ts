import { expect, it } from 'vitest';
import { rate, speedMetrics } from './speed';

it.each([
  ['lcp', 2500, 'good', '2.5 s'],
  ['lcp', 2501, 'fair', '2.6 s'],
  ['lcp', 4000, 'fair', '4.0 s'],
  ['lcp', 4001, 'poor', '4.1 s'],
  ['inp', 200, 'good', '200 ms'],
  ['inp', 201, 'fair', '201 ms'],
  ['inp', 501, 'poor', '501 ms'],
  ['cls', 0.1, 'good', '0.10'],
  ['cls', 0.101, 'fair', '0.11'],
  ['cls', 0.25, 'fair', '0.25'],
  ['cls', 0.251, 'poor', '0.26'],
  ['cls', 0.07, 'good', '0.07'],
  ['cls', null, null, '—'],
] as const)('rates and shows %s %s as %s, %s', (metric, value, rating, text) => {
  expect([rate(metric, value), speedMetrics[metric].format(value)]).toEqual([rating, text]);
});
