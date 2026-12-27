// The demos on the home page are made up, but their numbers must agree with each other.
import assert from 'node:assert/strict';
import { issues, periods, stops } from '../src/lib/demo.ts';

const [week, month] = periods;
const sum = (values) => values.reduce((total, value) => total + value, 0);
const number = (text) => Number(text.replaceAll(',', ''));

assert.deepEqual(week.days, month.days.slice(-7), 'the last 7 days must be the same in both periods');

for (const { id, days, before, peak, stats } of periods) {
  const [, visitors, change] = stats[0];

  assert.equal(number(visitors), sum(days), `${id}: visitors`);
  assert.equal(number(change.slice(1, -1)), Math.abs(Math.round((sum(days) / sum(before) - 1) * 100)), `${id}: change`);
  assert.equal(number(peak.split(' ')[0]), Math.max(...days), `${id}: peak`);
}

assert.equal(week.peak.split(' ').at(-1), month.peak.split(' ').at(-1), 'the busiest day must have one date');

const weekViews = Object.fromEntries(week.pages);

for (const { path, visitors, errors = 0 } of stops) {
  const found = issues.filter((issue) => issue.steps[0][1] === path);

  assert.equal(errors, sum(found.map((issue) => issue.events)), `${path}: errors of its issues`);
  assert.ok(visitors <= weekViews[path], `${path}: more visitors than views`);
}

console.log('The demo numbers agree.');
