import { expect, it } from 'vitest';
import { rate, speedMetrics } from './speed';

it('rates the number that is shown', () => {
  expect([2549, 2551, 4049, 4051].map((ms) => rate('lcp', ms))).toEqual(['good', 'fair', 'fair', 'poor']);
  expect([2549, 2551].map(speedMetrics.lcp.format)).toEqual(['2.5 s', '2.6 s']);
  expect([200, 201, 500, 501].map((ms) => rate('inp', ms))).toEqual(['good', 'fair', 'fair', 'poor']);
  expect([0.1, 0.104, 0.106, 0.25, 0.256].map((value) => rate('cls', value))).toEqual([
    'good',
    'good',
    'fair',
    'fair',
    'poor',
  ]);
  expect(rate('cls', null)).toBeNull();
});
