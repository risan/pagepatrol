import { afterEach, expect, it, vi } from 'vitest';
import { effectScope, nextTick, ref } from 'vue';
import { useResource } from './resource';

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
  await vi.waitFor(() => expect(data.value).toEqual({ name: '/two' }));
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
