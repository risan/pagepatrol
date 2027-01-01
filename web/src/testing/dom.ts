import { vi } from 'vitest';

/** Looks more often than the default of 50 ms. Waits long, because a busy computer takes seconds to load a page. */
export const until = <T>(check: () => T) => vi.waitFor(check, { interval: 2, timeout: 10_000 });

export const text = () => document.body.textContent;

export const button = (name: string, root: ParentNode = document) =>
  [...root.querySelectorAll('button')].find(
    (item) => (item.getAttribute('aria-label') ?? item.textContent?.trim()) === name,
  )!;

export const link = (name: string) =>
  [...document.querySelectorAll('a')].find((item) => item.textContent?.trim() === name)!;

export function type(input: HTMLInputElement, value: string): void {
  input.value = value;
  input.dispatchEvent(new Event('input'));
}

export interface Call {
  method: string;
  url: string;
  body: unknown;
}

export type Answer = object | Promise<object>;

/**
 * Stands in for the server: `answers` is keyed by the path below `/dashboard/api`. Without an answer, a request stays
 * on its way.
 */
export function fakeApi(answers: Record<string, (url: URL) => Answer>): Call[] {
  const calls: Call[] = [];
  vi.stubGlobal('fetch', async (path: string, { method = 'GET', body }: { method?: string; body?: string } = {}) => {
    const url = new URL(path, 'http://localhost');
    calls.push({ method, url: path, body: body && JSON.parse(body) });
    const answer = await answers[url.pathname.replace('/dashboard/api', '')]?.(url);

    return answer instanceof Response ? answer : answer ? Response.json(answer) : new Promise(() => {});
  });

  return calls;
}
