// @vitest-environment happy-dom
import { afterEach, expect, it, vi } from 'vitest';
import { effectScope, nextTick, ref } from 'vue';
import { forgetAnswers, useResource } from './resource';
import { until } from './testing/dom';

afterEach(() => vi.unstubAllGlobals());

it('drops a slow answer to an older question, and keeps the answer when a refresh fails', async () => {
  const slow = Promise.withResolvers<Response>();
  let broken = false;
  vi.stubGlobal('fetch', async (url: string) => {
    if (broken) {
      return Response.json({ error: 'Try later' }, { status: 500 });
    }

    return url === '/one' ? slow.promise : Response.json({ name: url });
  });

  const url = ref('/one');
  const scope = effectScope();
  const { data, error, loading, refresh } = scope.run(() => useResource<{ name: string }>(() => url.value))!;
  url.value = '/two';
  await nextTick();
  await until(() => expect(data.value).toEqual({ name: '/two' }));
  slow.resolve(Response.json({ name: '/one' }));
  await new Promise((resolve) => setTimeout(resolve));
  expect(data.value).toEqual({ name: '/two' });

  broken = true;
  await refresh();
  expect([data.value, error.value, loading.value]).toEqual([{ name: '/two' }, 'Try later', false]);

  url.value = '/one';
  await nextTick();
  expect([data.value, loading.value]).toEqual([null, true]);
  scope.stop();
});

it('shows the last answer of an address at once, until a log out or for the last ten', async () => {
  vi.stubGlobal('fetch', async (url: string) => Response.json({ name: url }));
  const url = ref('/a0');
  const scope = effectScope();
  const { data } = scope.run(() => useResource<{ name: string }>(() => url.value))!;
  const visit = async (next: string) => {
    url.value = next;
    await nextTick();
    const before = data.value?.name;
    await until(() => expect(data.value?.name).toBe(next));

    return before;
  };

  for (let number = 0; number <= 10; number += 1) {
    await visit(`/a${number}`);
  }

  expect(await visit('/a10')).toBe('/a10');
  expect(await visit('/a9')).toBe('/a9');
  expect(await visit('/a0')).toBeUndefined();

  forgetAnswers();
  expect(await visit('/a9')).toBeUndefined();
  scope.stop();
});

it('keeps a change on the page and for the next visit, over an older answer on its way', async () => {
  const slow = Promise.withResolvers<Response>();
  let reads = 0;
  vi.stubGlobal('fetch', async () => {
    reads += 1;

    return reads === 1 ? slow.promise : new Promise(() => {});
  });
  const url = ref('/issue');
  const scope = effectScope();
  const { data, loading, change } = scope.run(() => useResource<string>(() => url.value))!;
  change('resolved');
  slow.resolve(Response.json('open'));
  await new Promise((resolve) => setTimeout(resolve));
  expect([data.value, loading.value]).toEqual(['resolved', false]);

  url.value = '/other';
  await nextTick();
  url.value = '/issue';
  await nextTick();
  expect(data.value).toBe('resolved');
  scope.stop();
});

it('reads old numbers again when the tab is shown, and only then', async () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  let reads = 0;
  let broken = false;
  vi.stubGlobal('fetch', async () => {
    reads += 1;

    return broken ? Response.json({ error: 'Try later' }, { status: 500 }) : Response.json(reads);
  });
  const scope = effectScope();
  const { data, error, loading } = scope.run(() => useResource<number>(() => '/jobs'))!;
  const show = () => document.dispatchEvent(new Event('visibilitychange'));
  await until(() => expect(data.value).toBe(1));
  show();
  expect(reads).toBe(1);

  vi.setSystemTime(Date.now() + 6 * 60_000);
  show();
  expect(loading.value).toBe(false);
  await until(() => expect(data.value).toBe(2));

  // A failed quiet read leaves the page as it is.
  broken = true;
  vi.setSystemTime(Date.now() + 6 * 60_000);
  show();
  await until(() => expect(reads).toBe(3));
  await new Promise((resolve) => setTimeout(resolve));
  expect([data.value, error.value, loading.value]).toEqual([2, '', false]);

  scope.stop();
  show();
  expect(reads).toBe(3);
  vi.useRealTimers();
});

it('stops a read that nobody waits for, and does nothing after the page is gone', async () => {
  const signals: AbortSignal[] = [];
  vi.stubGlobal('fetch', (_: string, { signal }: { signal: AbortSignal }) => {
    signals.push(signal);

    return new Promise(() => {});
  });
  const url = ref('/one');
  const scope = effectScope();
  const { data, refresh, change } = scope.run(() => useResource<string>(() => url.value))!;
  url.value = '/two';
  await nextTick();
  expect(signals.map(({ aborted }) => aborted)).toEqual([true, false]);
  scope.stop();
  expect(signals[1].aborted).toBe(true);

  // A change that ends after a log out.
  forgetAnswers();
  change('private');
  await refresh();
  expect(signals).toHaveLength(2);
  const next = effectScope();
  expect([data.value, next.run(() => useResource<string>(() => '/two'))!.data.value]).toEqual([null, null]);
  next.stop();
});

it('says that a kept answer is not confirmed yet, and forgets a deleted one', async () => {
  vi.stubGlobal('fetch', async (url: string) => Response.json(url));
  const visit = async () => {
    const scope = effectScope();
    const resource = scope.run(() => useResource<string>(() => '/issue'))!;
    const first = [resource.data.value, resource.kept.value];
    await until(() => expect([resource.data.value, resource.kept.value]).toEqual(['/issue', false]));

    return { scope, first, forget: resource.forget };
  };
  forgetAnswers();
  const before = await visit();
  before.scope.stop();
  const again = await visit();
  expect(again.first).toEqual(['/issue', true]);
  again.forget();
  again.scope.stop();
  const after = await visit();
  expect(after.first).toEqual([null, false]);
  after.scope.stop();
});

it('keeps the page as it is when a dialog opens during a quiet read', async () => {
  vi.useFakeTimers({ toFake: ['Date'] });
  let answer: Promise<Response> | Response = Response.json(1);
  vi.stubGlobal('fetch', async () => answer);
  const scope = effectScope();
  const { data } = scope.run(() => useResource<number>(() => '/quiet'))!;
  await until(() => expect(data.value).toBe(1));
  const slow = Promise.withResolvers<Response>();
  answer = slow.promise;
  vi.setSystemTime(Date.now() + 6 * 60_000);
  document.dispatchEvent(new Event('visibilitychange'));
  document.body.innerHTML = '<dialog open></dialog>';
  slow.resolve(Response.json(2));
  await new Promise((resolve) => setTimeout(resolve));
  expect(data.value).toBe(1);

  document.body.innerHTML = '';
  answer = Response.json(3);
  document.dispatchEvent(new Event('visibilitychange'));
  await until(() => expect(data.value).toBe(3));
  scope.stop();
  vi.useRealTimers();
});
