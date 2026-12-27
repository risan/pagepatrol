import { describe, expect, it } from 'vitest';
import { fixLabel, fixRef, fixUrl, interval, issuePrompt, issueTitle, statusText } from './triage';

const SHA = '0123456789abcdef0123456789abcdef01234567';

describe('a linked fix', () => {
  it.each([
    ['https://github.com/owner/repo.js/pull/12/files#diff-1', 'owner/repo.js#12', 'owner/repo.js/issues/12'],
    [' github.com/owner/repo/issues/7?x=1 ', 'owner/repo#7', 'owner/repo/issues/7'],
    [`https://www.github.com/owner/repo/commit/${SHA.toUpperCase()}`, `owner/repo@${SHA}`, `owner/repo/commit/${SHA}`],
    ['owner/repo#7', 'owner/repo#7', 'owner/repo/issues/7'],
    [`https://github.com/owner/repo/pull/12/commits/${SHA}`, `owner/repo@${SHA}`, `owner/repo/commit/${SHA}`],
    [SHA, SHA, null],
    ['https://evil.test/github.com/owner/repo/pull/1', 'https://evil.test/github.com/owner/repo/pull/1', null],
    ['https://github.com/owner/repo/issues/12-34', 'https://github.com/owner/repo/issues/12-34', null],
    ['https://github.com/owner/repo/commit/main', 'https://github.com/owner/repo/commit/main', null],
    ['owner/..#12', 'owner/..#12', null],
    ['  ', null, null],
  ])('reads %s', (text, ref, page) => {
    expect(fixRef(text)).toBe(ref);
    expect(fixUrl(ref)).toBe(page && `https://github.com/${page}`);
  });

  it('shows a short commit', () => {
    expect(fixLabel(`owner/repo@${SHA}`)).toBe('owner/repo@0123456');
    expect(fixLabel(SHA)).toBe('0123456');
    expect(fixLabel('owner/repo#1234567890')).toBe('owner/repo#1234567890');
  });
});

describe('the status of an issue', () => {
  const ignored = {
    status: 'ignored' as const,
    count: 40,
    ignore_until: null,
    ignore_count: null,
    resolved_after: null,
  };

  it('says how long it is ignored', () => {
    const soon = Date.now() + 1e9;
    expect(statusText(ignored)).toBe('Ignored');
    expect(statusText({ ...ignored, ignore_count: 1140 })).toBe('Ignored for 1,100 more events');
    expect(statusText({ ...ignored, ignore_count: 41 })).toBe('Ignored for 1 more event');
    expect(statusText({ ...ignored, ignore_until: Date.now() - 1 })).toBe('Ignored until the next event');
    expect(statusText({ ...ignored, ignore_until: soon })).toMatch(/^Ignored until .*\d$/);
    expect(statusText({ ...ignored, ignore_until: soon, ignore_count: 50 })).toMatch(/\d or for 10 more events$/);
  });

  it('says from which release on it is resolved', () => {
    expect(statusText({ ...ignored, status: 'resolved' })).toBe('Resolved');
    expect(statusText({ ...ignored, status: 'resolved', resolved_after: 'abc1234' })).toBe(
      'Resolved in the release after abc1234',
    );
    expect(statusText({ ...ignored, status: 'open', resolved_after: 'abc1234', ignore_count: 41 })).toBe('Open');
  });
});

it('shows the time between two runs in its biggest unit', () => {
  expect([1, 5, 60, 90, 1440, 10080].map(interval)).toEqual([
    'Every minute',
    'Every 5 minutes',
    'Every hour',
    'Every 90 minutes',
    'Every day',
    'Every 7 days',
  ]);
});

it('names the event in the prompt for an assistant', () => {
  expect(issuePrompt(7, 2, 1700)).toMatch(/issue_id 7\).*ts 1700 \(sample 2/);
  expect(issuePrompt(7, 0, undefined)).toMatch(/No sample was stored/);
});

describe('issueTitle', () => {
  it('names an issue without a type by its level', () => {
    expect(issueTitle({ type: 'TypeError', level: 'error' })).toBe('TypeError');
    expect(issueTitle({ type: '', level: 'error' })).toBe('Error');
    expect(issueTitle({ type: '', level: 'info' })).toBe('Message');
  });
});
