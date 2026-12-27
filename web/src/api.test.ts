import { afterEach, expect, it, vi } from 'vitest';
import { api, LOGIN_URL, onLoggedOut } from './api';
import { nextPage } from './next-page';

afterEach(() => vi.unstubAllGlobals());

function answer(status: number, body: unknown = {}): void {
  vi.stubGlobal('fetch', async () => Response.json(body, { status }));
}

it('opens the login when the session ended, but not for a wrong password', async () => {
  const openLogin = vi.fn();
  onLoggedOut(openLogin);
  answer(401, { error: 'Wrong password' });
  await expect(api(LOGIN_URL, { method: 'POST', json: {} })).rejects.toThrow('Wrong password');
  expect(openLogin).not.toHaveBeenCalled();
  await expect(api('/dashboard/api/sites')).rejects.toMatchObject({ status: 401 });
  expect(openLogin).toHaveBeenCalledOnce();
});

it('explains an answer that is not from the server', async () => {
  vi.stubGlobal('fetch', async () => new Response('<html>', { status: 502 }));
  await expect(api('/x')).rejects.toThrow(/error 502/);
  vi.stubGlobal('fetch', async () => new Response('<html>'));
  await expect(api('/x')).rejects.toThrow(/cannot read/);
  vi.stubGlobal('fetch', async () => Promise.reject(new TypeError('Failed to fetch')));
  await expect(api('/x')).rejects.toThrow(/Check your connection/);
});

it('returns after the login only to a page of the dashboard', () => {
  for (const page of ['/dashboard', '/dashboard?site=a.com', '/dashboard/errors/7?q=x']) {
    expect(nextPage(page)).toBe(page);
  }

  for (const page of [
    'https://evil.test/dashboard',
    '//evil.test',
    '/dashboardx',
    '/authorize',
    undefined!,
    null,
    ['/dashboard/jobs'],
  ]) {
    expect(nextPage(page)).toBe('/dashboard');
  }
});
