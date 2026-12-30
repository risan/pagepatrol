// @vitest-environment happy-dom
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { createApp, h } from 'vue';
import { site } from '../testing/data';
import { button, fakeApi, text, type, until, type Answer, type Call } from '../testing/dom';
import { sites } from '../workspace';
import SiteSettings from './SiteSettings.vue';

let answers: Record<string, (url: URL) => Answer>;
let calls: Call[];
let saved: () => void;
let unmount: () => void;
let name: string;

beforeEach(async () => {
  name = 'Shop';
  answers = {
    '/sites': () => ({ sites: [{ ...site('site-1', 'example.com'), name }] }),
    '/errors/projects': () => ({ projects: [] }),
  };
  calls = fakeApi(answers);
  saved = vi.fn();
  const app = createApp({
    render: () => sites.value[0] && h(SiteSettings, { site: sites.value[0], onSaved: saved }),
  });
  sites.value = [{ ...site('site-1', 'example.com'), name }];
  app.mount(document.body);
  unmount = () => app.unmount();
  await until(() => expect(button('Save')).toBeDefined());
});

afterEach(() => {
  unmount();
  vi.unstubAllGlobals();
});

const nameInput = () => document.querySelector<HTMLInputElement>('input[type="text"]')!;
const changes = () => calls.filter(({ method }) => method !== 'GET').map(({ method, body }) => [method, body]);
const answerChange = (answer: () => object) => {
  const list = answers['/sites'];
  answers['/sites'] = (url) => (calls.at(-1)!.method === 'GET' ? list(url) : answer());
};

it('sends only what the owner changed, and nothing without a change', async () => {
  button('Save').click();
  expect(saved).toHaveBeenCalledTimes(1);
  expect(changes()).toEqual([]);

  answerChange(() => ({ ok: true }));
  type(nameInput(), 'Store');
  button('Save').click();
  await until(() => expect(saved).toHaveBeenCalledTimes(2));
  expect(changes()).toEqual([['PATCH', { id: 'site-1', name: 'Store' }]]);
});

it('sends the uptime settings, also an address that is empty again', async () => {
  answerChange(() => ({ ok: true }));
  const address = () => document.querySelector<HTMLInputElement>('input[placeholder*="/health"]')!;
  const toggle = () => document.querySelector<HTMLInputElement>('input[type="checkbox"]')!;
  expect(address()).toBeNull();
  toggle().click();
  await until(() => expect(address()).not.toBeNull());
  type(address(), '/health');
  type(address(), '');
  button('Save').click();
  await until(() => expect(saved).toHaveBeenCalledTimes(1));
  // The answers of this test still have the checks off.
  await until(() => expect(address()).toBeNull());
  toggle().click();
  await until(() => expect(address()).not.toBeNull());
  type(address(), 'not an address');
  toggle().click();
  await until(() => expect(address()).toBeNull());
  button('Save').click();
  await until(() => expect(saved).toHaveBeenCalledTimes(2));
  expect(changes()).toEqual([
    ['PATCH', { id: 'site-1', uptime: true, uptime_address: '' }],
    ['PATCH', { id: 'site-1', uptime: false }],
  ]);
});

it('empties the address to check when the checks are switched off with it', async () => {
  answerChange(() => ({ ok: true }));
  const address = () => document.querySelector<HTMLInputElement>('input[placeholder*="/health"]')!;
  const toggle = () => document.querySelector<HTMLInputElement>('input[type="checkbox"]')!;
  toggle().click();
  await until(() => expect(address()).not.toBeNull());
  type(address(), '/health?key=secret');
  type(address(), '');
  toggle().click();
  await until(() => expect(address()).toBeNull());
  button('Save').click();
  await until(() => expect(saved).toHaveBeenCalledTimes(1));
  expect(changes()).toEqual([['PATCH', { id: 'site-1', uptime: false, uptime_address: '' }]]);
});

it('shows what the server has after a failed change', async () => {
  answerChange(() => Response.json({ error: 'Try later' }, { status: 500 }));
  type(nameInput(), 'Store');
  // What another tab saved in the meantime.
  name = 'Boutique';
  button('Save').click();
  await until(() => expect(text()).toContain('Try later'));
  await until(() => expect(nameInput().value).toBe('Boutique'));
  expect(saved).not.toHaveBeenCalled();
});

it('removes a site only after its domain is typed', async () => {
  answerChange(() => ({ ok: true }));
  button('Remove site…').click();
  await until(() => expect(button('Remove site')).toBeDefined());
  const confirm = document.querySelector<HTMLInputElement>('.danger input')!;
  type(confirm, 'example.co');
  expect(button('Remove site').disabled).toBe(true);
  type(confirm, 'Example.com');
  await until(() => expect(button('Remove site').disabled).toBe(false));
  button('Remove site').click();
  await until(() => expect(saved).toHaveBeenCalled());
  expect(changes()).toEqual([['DELETE', { id: 'site-1', domain: 'Example.com' }]]);
});
