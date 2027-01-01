import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import source from './tracker.js?raw';

const BASE = 'https://stats.example.com';

/** Answers as the server does. It keeps the views and likes of each page of example.com, and what was counted. */
class FakeServer {
  counts = new Map<string, { views: number; likes: number }>();
  events: string[] = [];

  answer(url: URL, body: Record<string, unknown> | null): unknown {
    const slug = String(body?.slug ?? url.searchParams.get('slug') ?? String(body?.path ?? '').replace(/^\/|\/$/g, ''));
    const counts = this.counts.get(slug) ?? { views: 0, likes: 0 };
    this.counts.set(slug, counts);

    if (url.pathname === '/api/v1/stats') {
      return { site: 'example.com', slug, ...counts };
    }

    this.events.push(url.pathname);

    if (url.pathname === '/api/v1/views') {
      counts.views += 1;
      return { ok: true, id: this.events.length, slug, ...counts };
    }

    if (url.pathname === '/api/v1/likes') {
      counts.likes += Number(body?.count);
      return { ok: true, ...counts };
    }

    return { ok: true };
  }
}

let server: FakeServer;

beforeEach(() => {
  server = new FakeServer();
});

interface FakeOptions {
  /** What another script put on the page before. */
  window?: Record<string, unknown>;
  /** The attribute data-legacy of the script tag. */
  legacy?: string;
  /** The page names, by the name of their meta tag. */
  metas?: Record<string, string>;
  hostname?: string;
  search?: string;
  site?: string | null;
  auto?: string | null;
  outbound?: string;
  webdriver?: boolean;
  missing?: boolean;
  // What this browser stored earlier; null makes storage throw.
  stored?: Record<string, string> | null;
  replaceStateFails?: boolean;
  slugMeta?: string | null;
  prerendering?: boolean;
  // Holds back the fetch for a path until the returned promise resolves.
  gate?: (path: string) => Promise<void> | undefined;
  /** In place of the fake server. */
  answer?: () => Promise<Response>;
  throwOnQuery?: boolean;
  beaconAccepted?: boolean;
  scroll?: { height: number; view: number; top: number };
  /** What the browser measured before the script ran, by its type. Other types are not supported. */
  measured?: Record<string, object[]>;
  /** When a prepared page was opened, and how many clicks and keys it got. */
  unobservable?: string;
  noNavigation?: boolean;
  activationStart?: number;
  interactionCount?: number;
  /** When the tab went to the background, before the script ran. */
  hiddenAt?: number;
}

class FakeCustomEvent {
  constructor(
    public type: string,
    public init: { detail: unknown },
  ) {}

  get detail(): unknown {
    return this.init.detail;
  }
}

/**
 * Runs the tracker against fake browser globals and the fake server.
 */
function runTracker(options: FakeOptions = {}) {
  const hostname = options.hostname ?? 'example.com';
  const listeners: Record<string, { fn: (event?: unknown) => void; capture: boolean }[]> = {};
  const dispatched: FakeCustomEvent[] = [];
  const beacons: { url: string; body: string }[] = [];
  const requests: { url: string; body: unknown }[] = [];

  const location = {
    hostname,
    pathname: '/blog/first/',
    origin: `https://${hostname}`,
    search: options.search ?? '',
    get href() {
      return `https://${hostname}${this.pathname}${this.search}`;
    },
  };

  const document = {
    currentScript: {
      hasAttribute: (name: string) => name === 'data-missing' && options.missing === true,
      src: `${BASE}/script.js`,
      getAttribute: (name: string) => {
        if (name === 'data-site') {
          return options.site === undefined ? 'example.com' : options.site;
        }

        if (name === 'data-legacy') {
          return options.legacy ?? null;
        }

        if (name === 'data-outbound') {
          return options.outbound ?? null;
        }

        if (name === 'data-auto') {
          return options.auto ?? null;
        }

        return null;
      },
    },
    referrer: 'https://www.google.com/?q=secret#part',
    visibilityState: options.prerendering ? 'hidden' : 'visible',
    prerendering: options.prerendering ?? false,
    documentElement: options.scroll
      ? { scrollHeight: options.scroll.height, clientHeight: options.scroll.view, scrollTop: options.scroll.top }
      : undefined,
    body: options.scroll ? { scrollHeight: options.scroll.height } : undefined,
    querySelector: (selector: string) => {
      if (options.throwOnQuery) {
        throw new Error('broken page');
      }

      const name = selector.match(/name="(.+?)"/)![1];
      const slug = options.metas?.[name] ?? (name === 'pagepatrol:slug' ? options.slugMeta : undefined);
      return slug ? { getAttribute: () => slug } : null;
    },
    addEventListener: (type: string, fn: () => void, options?: { capture?: boolean }) => {
      (listeners[`document:${type}`] ??= []).push({ fn, capture: options?.capture === true });
    },
    dispatchEvent: (event: FakeCustomEvent) => {
      dispatched.push(event);
      return true;
    },
  };

  const window: Record<string, unknown> = {
    ...options.window,
    innerHeight: options.scroll ? options.scroll.view : 0,
    scrollY: options.scroll ? options.scroll.top : 0,
    addEventListener: (type: string, fn: () => void) => {
      (listeners[`window:${type}`] ??= []).push({ fn, capture: false });
    },
  };

  const replaced: string[] = [];
  const history = {
    state: { from: 'router' },
    replaceState(state: unknown, _title: string, url: URL) {
      if (options.replaceStateFails) {
        throw new Error('too many calls');
      }

      expect(state).toEqual({ from: 'router' });
      location.search = url.search;
      replaced.push(String(url));
    },
    pushState(_state: unknown, _title: string, url: string) {
      location.pathname = url;
    },
  };

  const navigator = {
    webdriver: options.webdriver ?? false,
    sendBeacon: (url: string, body: string) => {
      if (options.beaconAccepted === false) {
        return false;
      }

      beacons.push({ url, body });
      return true;
    },
  };

  const fetch = async (url: string, init?: RequestInit) => {
    const body = init?.body ? JSON.parse(String(init.body)) : null;
    requests.push({ url, body });
    const gate = body?.path ? options.gate?.(body.path) : undefined;
    if (gate) {
      await gate;
    }

    return options.answer ? options.answer() : Response.json(server.answer(new URL(url), body));
  };

  const stored = options.stored === undefined ? {} : options.stored;
  const localStorage = {
    getItem: (key: string) => stored![key] ?? null,
    setItem: (key: string, value: string) => {
      stored![key] = value;
    },
  };

  /** Entries wait here until the browser calls the observer, or the script takes them. */
  const waiting: Record<string, object[]> = { ...options.measured };
  const deliver: (() => void)[] = [];
  const observed: string[] = [];
  const stopped: string[] = [];
  class FakeObserver {
    static supportedEntryTypes = Object.keys(options.measured ?? {});
    types: string[] = [];

    constructor(callback: (list: { getEntries: () => object[] }) => void) {
      deliver.push(() => {
        const entries = this.takeRecords();
        callback({ getEntries: () => entries });
      });
    }

    observe({ type }: { type: string }) {
      if (type === options.unobservable) {
        throw new Error('not here');
      }

      this.types.push(type);
      observed.push(type);
    }

    takeRecords() {
      return this.types.flatMap((entryType) => waiting[entryType].splice(0).map((entry) => ({ entryType, ...entry })));
    }

    disconnect() {
      stopped.push(...this.types);
    }
  }
  const performance = {
    interactionCount: options.interactionCount,
    getEntriesByType: (type: string) => {
      if (type === 'navigation') {
        return options.noNavigation ? [] : [{ activationStart: options.activationStart ?? 0 }];
      }

      return options.hiddenAt === undefined ? [] : [{ name: 'hidden', startTime: options.hiddenAt }];
    },
  };

  const warn = vi.fn();
  const globals = {
    PerformanceObserver: FakeObserver,
    performance,
    window,
    document,
    navigator,
    location,
    history,
    localStorage,
    fetch,
    console: { warn, error: warn, log: warn },
    CustomEvent: FakeCustomEvent,
  };
  new Function(...Object.keys(globals), source)(...Object.values(globals));

  const api = window.pagePatrol as {
    pageview: () => Promise<unknown>;
    like: (count?: number, opts?: { slug?: string; keepalive?: boolean }) => Promise<unknown>;
    click: (name: string) => Promise<unknown>;
    stats: (slug?: string) => Promise<unknown>;
    last: Promise<unknown>;
  };

  /** When the page stops the event, only the listeners of the capture phase get it. */
  const fire = (key: string, event?: unknown) => {
    for (const { fn, capture } of listeners[key] ?? []) {
      if (capture || !(event as { stopped?: boolean } | undefined)?.stopped) {
        fn(event);
      }
    }
  };

  /** The reader looks for 2 seconds and leaves. Returns the last message about the page. */
  const leave = async () => {
    await api.last;
    vi.setSystemTime(Date.now() + 2000);
    document.visibilityState = 'hidden';
    fire('document:visibilitychange');
    return JSON.parse(beacons.at(-1)!.body);
  };

  return {
    api,
    beacons,
    requests,
    dispatched,
    window,
    document,
    history,
    location,
    fire,
    warn,
    stored,
    replaced,
    performance,
    waiting,
    deliver,
    observed,
    stopped,
    leave,
  };
}

function nextTick(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

it('needs no cookies or timers, and does nothing outside a browser', () => {
  expect(source).not.toMatch(/sessionStorage|document\.cookie|indexedDB|setInterval/);
  expect(() => new Function('document', source)(undefined)).not.toThrow();
});

describe('tracker behavior', () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it('sends a page view, then reports the answer to the page', async () => {
    const tracker = runTracker({ search: '?utm_source=Newsletter&utm_campaign=launch' });

    const data = await tracker.api.last;
    expect(data).toMatchObject({ ok: true, views: 1, likes: 0 });
    expect(tracker.requests[0]).toEqual({
      url: `${BASE}/api/v1/views`,
      body: {
        site: 'example.com',
        path: '/blog/first/',
        referrer: 'https://www.google.com/',
        utm_source: 'Newsletter',
        utm_campaign: 'launch',
      },
    });
    expect(tracker.dispatched.map((e) => [e.type, e.detail])).toEqual([
      ['pagepatrol:pageview', { slug: 'blog/first', views: 1, likes: 0 }],
      ['cf-analytics:pageview', { slug: 'blog/first', views: 1, likes: 0 }],
    ]);
  });

  it('uses the slug meta tag', async () => {
    const tracker = runTracker({ slugMeta: 'my-post' });
    await tracker.api.last;

    expect(tracker.requests[0].body).toMatchObject({ slug: 'my-post' });
    expect(tracker.dispatched[0].detail).toMatchObject({ slug: 'my-post' });
  });

  it('sends engaged time when the page is hidden', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    const tracker = runTracker();
    const { id } = (await tracker.api.last) as { id: number };
    vi.setSystemTime(Date.now() + 5000);

    tracker.document.visibilityState = 'hidden';
    tracker.fire('document:visibilitychange');

    expect(tracker.beacons).toHaveLength(1);
    expect(tracker.beacons[0].url).toBe(`${BASE}/api/v1/engagement`);
    expect(JSON.parse(tracker.beacons[0].body)).toEqual({ site: 'example.com', id, engaged_ms: 5000 });
  });

  it('tracks SPA navigation with the previous address as referrer, without its query', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    const tracker = runTracker({ search: '?token=secret' });
    await tracker.api.last;
    vi.setSystemTime(Date.now() + 2000);

    tracker.history.pushState({}, '', '/blog/first/');
    await nextTick();
    expect(tracker.requests).toHaveLength(1);

    tracker.history.pushState({}, '', '/about/');
    await nextTick();
    await tracker.api.last;

    expect(tracker.requests).toHaveLength(2);
    expect(tracker.requests[1].body).toMatchObject({ path: '/about/', referrer: 'https://example.com/blog/first/' });
    expect(tracker.beacons).toHaveLength(1);
    expect(JSON.parse(tracker.beacons[0].body)).toMatchObject({ engaged_ms: 2000 });
  });

  it('sends engaged time only when it grew (hidden then pagehide sends once)', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    const tracker = runTracker();
    await tracker.api.last;
    vi.setSystemTime(Date.now() + 3000);

    tracker.document.visibilityState = 'hidden';
    tracker.fire('document:visibilitychange');
    tracker.fire('window:pagehide');
    expect(tracker.beacons).toHaveLength(1);

    tracker.document.visibilityState = 'visible';
    tracker.fire('document:visibilitychange');
    vi.setSystemTime(Date.now() + 2000);
    tracker.document.visibilityState = 'hidden';
    tracker.fire('document:visibilitychange');

    expect(tracker.beacons.map((b) => JSON.parse(b.body).engaged_ms)).toEqual([3000, 5000]);
  });

  it('keeps the id of the latest page view when an older response arrives last', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    let releaseFirst: () => void = () => {};
    const firstHeld = new Promise<void>((resolve) => {
      releaseFirst = resolve;
    });
    const tracker = runTracker({
      gate: (path) => (path === '/blog/first/' ? firstHeld : undefined),
    });

    const first = tracker.api.last;
    await nextTick();
    tracker.history.pushState({}, '', '/about/');
    await nextTick();
    const second = (await tracker.api.last) as { id: number };
    expect(tracker.requests.map(({ body }) => (body as { path: string }).path)).toEqual(['/blog/first/', '/about/']);
    releaseFirst();
    expect(await first).not.toMatchObject({ id: second.id });
    await nextTick();
    await new Promise((resolve) => setTimeout(resolve, 20));

    vi.setSystemTime(Date.now() + 1000);
    tracker.document.visibilityState = 'hidden';
    tracker.fire('document:visibilitychange');

    expect(tracker.beacons).toHaveLength(1);
    expect(JSON.parse(tracker.beacons[0].body).id).toBe(second.id);
  });

  it('waits for a prerendered page to be shown, with last pending until then', async () => {
    const tracker = runTracker({ prerendering: true });
    const last = tracker.api.last;
    let settled = false;
    last.then(() => {
      settled = true;
    });
    await nextTick();
    expect(tracker.requests).toHaveLength(0);
    expect(settled).toBe(false);

    tracker.document.prerendering = false;
    tracker.document.visibilityState = 'visible';
    tracker.fire('document:prerenderingchange');

    expect(await last).toMatchObject({ ok: true, views: 1 });
    expect(tracker.requests).toHaveLength(1);
  });

  it('counts only the last path of a page that moved on before it was shown', async () => {
    const tracker = runTracker({ prerendering: true });
    tracker.history.pushState({}, '', '/about/');
    await nextTick();
    expect(tracker.requests).toHaveLength(0);

    tracker.document.prerendering = false;
    tracker.fire('document:prerenderingchange');
    await tracker.api.last;
    await nextTick();

    expect(tracker.requests.map(({ body }) => (body as { path: string }).path)).toEqual(['/about/']);
  });

  it('counts a page that the app reported before it was shown once, and not before', async () => {
    for (const auto of [undefined, 'false']) {
      const tracker = runTracker({ prerendering: true, auto });
      const first = tracker.api.pageview();
      const second = tracker.api.pageview();
      await nextTick();
      expect(tracker.requests).toHaveLength(0);

      tracker.document.prerendering = false;
      tracker.fire('document:prerenderingchange');
      expect(await first).toMatchObject({ ok: true });
      expect(await second).toMatchObject({ ok: true });
      await nextTick();
      expect(tracker.requests).toHaveLength(1);
    }
  });

  it('counts the way back in a single-page app, but nothing by itself with data-auto="false"', async () => {
    const move = async (tracker: ReturnType<typeof runTracker>) => {
      await tracker.api.last;
      tracker.history.pushState({}, '', '/about/');
      await nextTick();
      tracker.location.pathname = '/blog/first/';
      tracker.fire('window:popstate');
      await nextTick();
      return tracker.requests.map(({ body }) => (body as { path: string }).path);
    };

    expect(await move(runTracker())).toEqual(['/blog/first/', '/about/', '/blog/first/']);
    expect(await move(runTracker({ auto: 'false' }))).toEqual([]);
  });

  it.each([
    ['the network fails', () => Promise.reject(new TypeError('Failed to fetch'))],
    ['the server refuses', async () => Response.json({ error: 'Too many requests' }, { status: 429 })],
    ['the server fails', async () => new Response('<h1>502</h1>', { status: 502 })],
  ])('gives null to the page and never an error when %s', async (_, answer) => {
    const tracker = runTracker({ answer });

    expect(await tracker.api.last).toBeNull();
    expect(await tracker.api.like()).toBeNull();
    expect(await tracker.api.stats()).toBeNull();
    expect(tracker.dispatched[0]).toMatchObject({ type: 'pagepatrol:pageview', detail: null });
  });

  it('retries the engagement beacon when the browser refused it', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    const options: FakeOptions = { beaconAccepted: false };
    const tracker = runTracker(options);
    await tracker.api.last;
    vi.setSystemTime(Date.now() + 3000);

    tracker.document.visibilityState = 'hidden';
    tracker.fire('document:visibilitychange');
    expect(tracker.beacons).toHaveLength(0);

    options.beaconAccepted = true;
    tracker.fire('window:pagehide');
    expect(tracker.beacons.map((b) => JSON.parse(b.body).engaged_ms)).toEqual([3000]);
  });

  it('reads the slug after the router swapped the head, and never throws into the router', async () => {
    const options: FakeOptions = { slugMeta: 'first' };
    const tracker = runTracker(options);
    await tracker.api.last;

    tracker.history.pushState({}, '', '/about/');
    options.slugMeta = 'about-page';
    await nextTick();
    await tracker.api.last;
    expect(tracker.requests[1].body).toMatchObject({ path: '/about/', slug: 'about-page' });

    options.throwOnQuery = true;
    expect(() => tracker.history.pushState({}, '', '/broken/')).not.toThrow();
    await nextTick();
    expect(tracker.requests).toHaveLength(2);
  });

  it('exposes like and stats', async () => {
    const tracker = runTracker();
    await tracker.api.last;

    expect(await tracker.api.like(3)).toEqual({ ok: true, views: 1, likes: 3 });
    expect(await tracker.api.stats()).toEqual({ site: 'example.com', slug: 'blog/first', views: 1, likes: 3 });
    expect(await tracker.api.like(1, { slug: 'other' })).toEqual({ ok: true, views: 0, likes: 1 });
  });

  it('skips localhost, .local hosts and automated browsers', async () => {
    for (const options of [
      { hostname: 'localhost' },
      { hostname: 'mac.local' },
      { hostname: '127.0.0.1' },
      { webdriver: true },
    ]) {
      const tracker = runTracker(options);
      expect(await tracker.api.last).toBeNull();
      expect(await tracker.api.like(1)).toBeNull();
      expect(await tracker.api.stats('x')).toBeNull();
      expect(tracker.requests).toHaveLength(0);
    }
  });

  it('warns and stops without data-site, and honors data-auto="false"', async () => {
    const missing = runTracker({ site: null });
    expect(missing.warn).toHaveBeenCalled();
    expect(missing.requests).toHaveLength(0);

    const manual = runTracker({ auto: 'false' });
    expect(manual.requests).toHaveLength(0);
    await manual.api.pageview();
    expect(manual.requests).toHaveLength(1);
  });

  it('measures scroll depth, keeps the maximum, and resets on SPA navigation', async () => {
    vi.useFakeTimers({ toFake: ['Date', 'setTimeout', 'clearTimeout'] });
    const scroll = { height: 2000, view: 500, top: 0 };
    const tracker = runTracker({ scroll });
    await vi.runAllTimersAsync();
    await tracker.api.last;

    // Initial visible viewport covers 500 / 2000 = 25%.
    vi.setSystemTime(Date.now() + 1000);
    tracker.window.scrollY = 500;
    tracker.fire('window:scroll');
    await vi.advanceTimersByTimeAsync(250);
    // Scrolling back up must not lower max scroll depth.
    tracker.window.scrollY = 100;
    tracker.fire('window:scroll');
    await vi.advanceTimersByTimeAsync(250);

    tracker.document.visibilityState = 'hidden';
    tracker.fire('document:visibilitychange');
    expect(tracker.beacons).toHaveLength(1);
    expect(JSON.parse(tracker.beacons[0].body)).toMatchObject({ engaged_ms: 1500, scroll_depth: 50 });

    // Sends again if scroll depth grew even when engaged time did not.
    tracker.window.scrollY = 1500;
    tracker.fire('window:pagehide');
    expect(tracker.beacons).toHaveLength(2);
    expect(JSON.parse(tracker.beacons[1].body)).toMatchObject({ engaged_ms: 1500, scroll_depth: 100 });

    // Short page on SPA navigation resets max scroll depth to 100% of the new page.
    tracker.document.visibilityState = 'visible';
    tracker.window.scrollY = 0;
    if (tracker.document.documentElement) {
      tracker.document.documentElement.scrollHeight = 400;
    }

    if (tracker.document.body) {
      tracker.document.body.scrollHeight = 400;
    }

    tracker.history.pushState({}, '', '/short/');
    await vi.advanceTimersByTimeAsync(10);
    await tracker.api.last;
    tracker.fire('window:pagehide');
    expect(tracker.beacons).toHaveLength(3);
    expect(JSON.parse(tracker.beacons[2].body)).toMatchObject({ scroll_depth: 100 });
  });

  it('does not attribute the new SPA page scroll depth to the previous page', async () => {
    vi.useFakeTimers({ toFake: ['Date', 'setTimeout', 'clearTimeout'] });
    const tracker = runTracker({ scroll: { height: 2000, view: 500, top: 0 } });
    await vi.runAllTimersAsync();
    const first = (await tracker.api.last) as { id: number };

    // Scroll to 25% (500 / 2000) on the tall article.
    tracker.fire('window:scroll');
    await vi.advanceTimersByTimeAsync(250);

    // Router swaps DOM to a short 400px page right after pushState, before onNavigate runs.
    if (tracker.document.documentElement) {
      tracker.document.documentElement.scrollHeight = 400;
    }

    if (tracker.document.body) {
      tracker.document.body.scrollHeight = 400;
    }

    tracker.history.pushState({}, '', '/short/');
    await vi.advanceTimersByTimeAsync(10);
    await tracker.api.last;

    expect(tracker.beacons).toHaveLength(1);
    expect(JSON.parse(tracker.beacons[0].body)).toMatchObject({ id: first.id, scroll_depth: 25 });
  });

  it('names the path when a reader leaves before the id is there, and the id later, even if a new route is active', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    let release!: () => void;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    const tracker = runTracker({
      gate: (path) => (path === '/blog/first/' ? gate : undefined),
      scroll: { height: 2000, view: 500, top: 500 },
    });
    const pending = tracker.api.last;
    // The first view starts when the script itself has ended.
    await nextTick();
    vi.setSystemTime(Date.now() + 1200);
    tracker.document.visibilityState = 'hidden';
    tracker.fire('document:visibilitychange');
    tracker.fire('window:pagehide');
    tracker.location.pathname = '/next/';
    const next = (await tracker.api.pageview()) as { id: number };
    const byPath = { site: 'example.com', path: '/blog/first/', engaged_ms: 1200, scroll_depth: 50 };
    expect(tracker.beacons.map(({ body }) => JSON.parse(body))).toEqual([byPath]);
    release();
    const first = (await pending) as { id: number };
    expect(first.id).not.toBe(next.id);
    expect(tracker.beacons.map(({ body }) => JSON.parse(body))).toEqual([
      byPath,
      { site: 'example.com', id: first.id, engaged_ms: 1200, scroll_depth: 50 },
    ]);
  });

  it('names the path when leaving the page cancels the request for the view', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    const tracker = runTracker({ answer: () => Promise.reject(new TypeError('Failed to fetch')) });
    expect(await tracker.api.last).toBeNull();
    vi.setSystemTime(Date.now() + 1200);
    tracker.document.visibilityState = 'hidden';
    tracker.fire('document:visibilitychange');
    expect(tracker.beacons.map(({ body }) => JSON.parse(body))).toMatchObject([
      { path: '/blog/first/', engaged_ms: 1200 },
    ]);
  });

  it.each([400, 429, 502])('sends nothing after a view that failed with %i', async (status) => {
    vi.useFakeTimers({ toFake: ['Date'] });
    const tracker = runTracker({ answer: async () => new Response('no', { status }) });
    await tracker.api.last;
    vi.setSystemTime(Date.now() + 1200);
    tracker.document.visibilityState = 'hidden';
    tracker.fire('document:visibilitychange');
    expect(tracker.beacons).toEqual([]);
  });

  it('sends nothing about a view that the server did not count', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    const tracker = runTracker({ answer: async () => Response.json({ ok: true, id: null, views: 1, likes: 0 }) });
    await tracker.api.last;
    vi.setSystemTime(Date.now() + 1200);
    tracker.document.visibilityState = 'hidden';
    tracker.fire('document:visibilitychange');
    expect(tracker.beacons).toEqual([]);
  });

  it('does no background posting and only reports external HTTP link activations', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    const tracker = runTracker();
    const { id } = (await tracker.api.last) as { id: number };
    const click = (url: string, button = 0, defaultPrevented = false) => {
      const type = button ? 'auxclick' : 'click';
      tracker.fire('document:' + type, { type, button, defaultPrevented, target: { closest: () => new URL(url) } });
    };
    vi.setSystemTime(Date.now() + 60_000);
    click('https://example.com/read');
    click('http://www.example.com/read');
    click('mailto:someone@example.com');
    click('https://other.example/', 2);
    click('https://other.example/', 0, true);
    await nextTick();
    expect(tracker.requests).toHaveLength(1);
    expect(tracker.beacons).toHaveLength(0);

    click('https://github.com/password_reset/test');
    click('https://www.docs.example/private/abc?q=test#title');
    click('https://github.com/risan/demo/issues/5?utm_source=test', 1);
    await nextTick();
    expect(tracker.beacons.map(({ url, body }) => [url, JSON.parse(body)])).toEqual([
      [BASE + '/api/v1/outbound', { site: 'example.com', id, destination: 'github.com' }],
      [BASE + '/api/v1/outbound', { site: 'example.com', id, destination: 'docs.example' }],
      [BASE + '/api/v1/outbound', { site: 'example.com', id, destination: 'github.com/risan/demo' }],
    ]);
    tracker.document.visibilityState = 'hidden';
    tracker.fire('document:visibilitychange');
    tracker.fire('window:pagehide');
    expect(tracker.beacons).toHaveLength(4);
    expect(tracker.requests).toHaveLength(1);
  });

  const clickOn = (match: object | null, type = 'click', button = 0, link = false) => ({
    type,
    button,
    stopped: true,
    defaultPrevented: true,
    target: { closest: (selector: string) => (selector.includes('[data-pagepatrol-click]') ? match : link || null) },
  });
  const signUp = { getAttribute: (name: string) => (name === 'data-pagepatrol-click' ? 'Sign up' : null) };

  it('counts clicks on named buttons, also when the page stops the event or outbound links are off', async () => {
    const tracker = runTracker({ outbound: 'false' });
    const { id } = (await tracker.api.last) as { id: number };
    tracker.fire('document:click', clickOn(null));
    tracker.fire('document:click', clickOn(signUp));
    tracker.api.click('Form sent');
    await nextTick();
    expect(tracker.beacons.map(({ url, body }) => [url, JSON.parse(body)])).toEqual([
      [BASE + '/api/v1/clicks', { site: 'example.com', id, name: 'Sign up' }],
      [BASE + '/api/v1/clicks', { site: 'example.com', id, name: 'Form sent' }],
    ]);
  });

  it('counts the middle mouse button only on named links', async () => {
    const tracker = runTracker();
    await tracker.api.last;
    tracker.fire('document:auxclick', clickOn(signUp, 'auxclick', 1));
    tracker.fire('document:auxclick', clickOn(signUp, 'auxclick', 2, true));
    await nextTick();
    expect(tracker.beacons).toHaveLength(0);
    tracker.fire('document:auxclick', clickOn(signUp, 'auxclick', 1, true));
    await nextTick();
    expect(tracker.beacons).toHaveLength(1);
  });

  it('sends no clicks for ignored visits, on localhost, or on the 404 page', async () => {
    for (const options of [{ stored: { pagepulse: 'ignore' } }, { hostname: 'localhost' }, { missing: true }]) {
      for (const beaconAccepted of [true, false]) {
        const tracker = runTracker({ ...options, beaconAccepted });
        await tracker.api.last;
        tracker.fire('document:click', clickOn(signUp));
        await tracker.api.click('Sign up');
        await nextTick();
        expect(tracker.beacons).toHaveLength(0);
        expect(tracker.requests.filter(({ url }) => url.includes('/clicks'))).toHaveLength(0);
      }
    }
  });

  it('honors the outbound opt-out without disabling views', async () => {
    const tracker = runTracker({ outbound: 'false' });
    await tracker.api.last;
    tracker.fire('document:click', {
      type: 'click',
      button: 0,
      target: { closest: () => new URL('https://docs.example/') },
    });
    await nextTick();
    expect(tracker.requests).toHaveLength(1);
    expect(tracker.beacons).toHaveLength(0);
  });

  it('measures an app that shows its page after the load with the height of that page', async () => {
    const tracker = runTracker({ scroll: { height: 800, view: 800, top: 0 } });
    await tracker.api.last;
    tracker.fire('window:load');
    tracker.document.documentElement!.scrollHeight = 8000;
    tracker.document.body!.scrollHeight = 8000;
    tracker.fire('window:pagehide');

    expect(JSON.parse(tracker.beacons[0].body)).toMatchObject({ scroll_depth: 10 });
  });

  it('leaves out what a hidden tab scrolls by itself', async () => {
    vi.useFakeTimers({ toFake: ['Date', 'setTimeout', 'clearTimeout'] });
    const tracker = runTracker({ scroll: { height: 2000, view: 500, top: 0 } });
    await vi.advanceTimersByTimeAsync(15_000);
    await tracker.api.last;
    tracker.document.visibilityState = 'hidden';
    tracker.fire('document:visibilitychange');
    tracker.window.scrollY = 1500;
    tracker.fire('window:scroll');
    await vi.advanceTimersByTimeAsync(250);
    tracker.window.scrollY = 0;
    tracker.document.visibilityState = 'visible';
    tracker.fire('document:visibilitychange');
    await vi.advanceTimersByTimeAsync(1000);
    tracker.fire('window:pagehide');

    expect(JSON.parse(tracker.beacons.at(-1)!.body)).toMatchObject({ engaged_ms: 16_000, scroll_depth: 25 });
  });

  it('does not send scroll_depth for a tab that was never visible', async () => {
    const tracker = runTracker({ auto: 'false', scroll: { height: 400, view: 500, top: 0 } });
    tracker.document.visibilityState = 'hidden';
    await tracker.api.pageview();
    tracker.fire('window:pagehide');

    expect(tracker.beacons).toHaveLength(0);
  });
});

describe('ignoring own visits', () => {
  beforeEach(() => {
    server.counts.set('blog/first', { views: 12, likes: 3 });
  });

  it('turns counting off from the address, keeps the other parameters and still shows the counters', async () => {
    const tracker = runTracker({ search: '?a=1&pagepulse=ignore' });
    await tracker.api.last;

    expect(tracker.stored).toEqual({ pagepulse: 'ignore' });
    expect(tracker.replaced).toEqual(['https://example.com/blog/first/?a=1']);
    expect(tracker.dispatched[0].detail).toEqual({ slug: 'blog/first', views: 12, likes: 3 });
    expect(await tracker.api.last).toEqual({ ok: true, id: null, views: 12, likes: 3 });
    expect(await tracker.api.like(5)).toEqual({ ok: true, id: null, views: 12, likes: 3 });

    tracker.document.visibilityState = 'hidden';
    tracker.fire('document:visibilitychange');
    const link = { protocol: 'https:', hostname: 'github.com', pathname: '/' };
    tracker.fire('document:click', { type: 'click', button: 0, target: { closest: () => link } });
    await nextTick();

    expect(tracker.beacons).toEqual([]);
    expect(tracker.requests.every(({ url }) => url.startsWith(`${BASE}/api/v1/stats?`))).toBe(true);
    expect(server.events.length).toBe(0);
  });

  it('stays off on later pages until counting is turned on again', async () => {
    await runTracker({ stored: { pagepulse: 'ignore' } }).api.last;
    expect(server.events.length).toBe(0);

    const tracker = runTracker({ stored: { pagepulse: 'ignore' }, search: '?pagepatrol=count' });
    expect(await tracker.api.last).toMatchObject({ views: 13 });
    expect(tracker.stored).toEqual({ pagepulse: 'count' });
    expect(tracker.replaced).toEqual(['https://example.com/blog/first/']);
    expect(await runTracker({ stored: tracker.stored }).api.last).toMatchObject({ id: expect.any(Number) });
  });

  it('stores nothing for other readers and counts when storage is blocked', async () => {
    const reader = runTracker();
    expect(await reader.api.last).toMatchObject({ views: 13 });
    expect(reader.stored).toEqual({});
    expect(reader.replaced).toEqual([]);

    await runTracker({ stored: null }).api.last;
    expect(server.events.length).toBe(2);
  });

  it('follows a choice made in another tab, also for a page that was opened earlier', async () => {
    const stored: Record<string, string> = {};
    for (const search of ['', '?pagepatrol=count']) {
      delete stored.pagepulse;
      const tab = runTracker({ stored, search });
      expect(await tab.api.last).toMatchObject({ id: expect.any(Number) });
      runTracker({ stored, search: '?pagepatrol=ignore' });
      await nextTick();
      expect(stored).toEqual({ pagepulse: 'ignore' });

      const link = { protocol: 'https:', hostname: 'github.com', pathname: '/' };
      tab.fire('document:click', { type: 'click', button: 0, target: { closest: () => link } });
      await new Promise((resolve) => setTimeout(resolve, 5));
      tab.document.visibilityState = 'hidden';
      tab.fire('document:visibilitychange');
      await nextTick();
      expect(tab.beacons, search).toEqual([]);
      expect(await tab.api.like(1), search).toMatchObject({ id: null });
    }

    expect(server.events.length).toBe(2);
  });

  it('leaves any other value of the parameter alone', async () => {
    for (const search of ['?pagepatrol=other', '?pagepatrol=IGNORE', '?pagepatrol=', '?xpagepatrol=ignore']) {
      const reader = runTracker({ search });
      expect(await reader.api.last, search).toMatchObject({ id: expect.any(Number) });
      expect([reader.stored, reader.replaced], search).toEqual([{}, []]);

      const owner = runTracker({ search, stored: { pagepulse: 'ignore' } });
      expect(await owner.api.last, search).toMatchObject({ id: null });
      expect(owner.stored, search).toEqual({ pagepulse: 'ignore' });
    }
  });

  it('does not count this page when the choice cannot be stored or the address cannot change', async () => {
    const search = '?pagepatrol=ignore';
    const blocked = runTracker({ search, stored: null });
    expect(await blocked.api.last).toMatchObject({ id: null });
    expect(blocked.replaced).toHaveLength(1);

    const fixed = runTracker({ search, replaceStateFails: true });
    expect(await fixed.api.last).toMatchObject({ id: null });
    expect(fixed.stored).toEqual({ pagepulse: 'ignore' });
    expect(server.events.length).toBe(0);
  });

  it('uses the choice from the moment a prerendered page is opened, and stores none before', async () => {
    const stored: Record<string, string> = { pagepulse: 'ignore' };
    const counting = runTracker({ search: '?pagepatrol=count', prerendering: true, stored });
    await nextTick();
    expect(stored).toEqual({ pagepulse: 'ignore' });
    expect(counting.requests).toEqual([]);
    counting.fire('document:prerenderingchange');
    expect(await counting.api.last).toMatchObject({ id: expect.any(Number) });
    expect(stored).toEqual({ pagepulse: 'count' });

    for (const missing of [false, true]) {
      stored.pagepulse = 'count';
      const page = runTracker({ prerendering: true, stored, missing });
      stored.pagepulse = 'ignore';
      page.fire('document:prerenderingchange');
      await nextTick();
      await page.api.last;
    }

    expect(server.events.length).toBe(1);
  });
});

describe('websites made for PagePulse', () => {
  it('leaves the old name and the old event to the script of PagePulse on the same page', async () => {
    const pagePulse = { last: Promise.resolve({ id: 999 }) };
    const tracker = runTracker({ window: { cfAnalytics: pagePulse } });
    const { id } = (await tracker.api.last) as { id: number };
    tracker.api.click('Share');
    await nextTick();
    expect(tracker.window.cfAnalytics).toBe(pagePulse);
    expect(tracker.dispatched.map((event) => event.type)).toEqual(['pagepatrol:pageview']);
    expect(JSON.parse(tracker.beacons[0].body)).toMatchObject({ id, name: 'Share' });
  });

  it('leaves the old name and the old event alone when the page asks for it', async () => {
    const tracker = runTracker({ legacy: 'false' });
    await tracker.api.last;
    expect(tracker.window.cfAnalytics).toBeUndefined();
    expect(tracker.dispatched.map((event) => event.type)).toEqual(['pagepatrol:pageview']);
  });

  it('prefers the new name of a page, and still reads the old one', async () => {
    const old = { 'cf-analytics:slug': 'old-name' };
    const slugOf = async (metas: Record<string, string>) => {
      const tracker = runTracker({ metas });
      await tracker.api.last;
      return tracker.requests[0].body.slug;
    };
    expect(await slugOf(old)).toBe('old-name');
    expect(await slugOf({ ...old, 'pagepatrol:slug': 'new-name' })).toBe('new-name');
  });

  it('takes the address option that it knows, and leaves the other one alone', async () => {
    for (const search of ['?pagepatrol=other&pagepulse=ignore', '?pagepatrol=ignore&pagepulse=other']) {
      const owner = runTracker({ search });
      expect(await owner.api.last, search).toMatchObject({ id: null });
      expect(owner.location.search, search).toMatch(/^\?pagep\w+=other$/);
    }
  });

  it('keeps its own view when the script of PagePulse starts later', async () => {
    const tracker = runTracker();
    const { id } = (await tracker.api.last) as { id: number };
    tracker.window.cfAnalytics = { last: Promise.resolve({ id: 999 }) };
    tracker.api.click('Share');
    await nextTick();
    expect(JSON.parse(tracker.beacons[0].body)).toMatchObject({ id, name: 'Share' });
  });

  it('understands the old attribute and the old address parameter', async () => {
    const tracker = runTracker();
    await tracker.api.last;
    const button = { getAttribute: (name: string) => (name === 'data-pagepulse-click' ? 'Buy' : null) };
    const closest = (selector: string) => (selector.includes('[data-pagepulse-click]') ? button : null);
    tracker.fire('document:click', { type: 'click', button: 0, target: { closest } });
    await nextTick();
    expect(JSON.parse(tracker.beacons[0].body)).toMatchObject({ name: 'Buy' });

    const owner = runTracker({ search: '?pagepulse=ignore' });
    expect(await owner.api.last).toMatchObject({ id: null });
    expect([owner.stored, owner.location.search]).toEqual([{ pagepulse: 'ignore' }, '']);
  });
});

describe('missing pages', () => {
  it('reports the missing page once and nothing else', async () => {
    const tracker = runTracker({ missing: true });
    expect([await tracker.api.pageview(), await tracker.api.like(2), await tracker.api.last]).toEqual([
      null,
      null,
      null,
    ]);
    tracker.history.pushState({}, '', '/other/');
    tracker.document.visibilityState = 'hidden';
    tracker.fire('document:visibilitychange');
    await nextTick();

    expect(tracker.requests).toEqual([
      {
        url: `${BASE}/api/v1/missing`,
        body: { site: 'example.com', path: '/blog/first/', referrer: 'https://www.google.com/' },
      },
    ]);
    expect(tracker.beacons).toEqual([]);
  });

  it('waits until a prerendered page is opened, and skips a browser that is ignored', async () => {
    const tracker = runTracker({ missing: true, prerendering: true, auto: 'false' });
    expect(tracker.requests).toEqual([]);
    tracker.fire('document:prerenderingchange');
    await nextTick();
    expect(tracker.requests).toHaveLength(1);

    const ignored = runTracker({ missing: true, stored: { pagepulse: 'ignore' } });
    await nextTick();
    expect(ignored.requests).toEqual([]);
  });
});

describe('page speed', () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ['Date'] });
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  const paint = () => ({ 'largest-contentful-paint': [{ startTime: 80 }] });
  const click = (interactionId: number, duration: number) => ({ interactionId, duration });
  const jump = (startTime: number, value: number, hadRecentInput = false) => ({ startTime, value, hadRecentInput });

  it('sends what the browser measured with the reading time, and makes no request of its own', async () => {
    const tracker = runTracker({
      measured: {
        'largest-contentful-paint': [{ startTime: 900.4 }, { startTime: 1800.6 }],
        // One click has several entries, and a move of the mouse has no number.
        event: [click(7, 48), click(7, 120), click(0, 900)],
        'first-input': [click(7, 48)],
        // Two groups: 0.15 and 0.2. The jump after a click does not count.
        'layout-shift': [jump(100, 0.05), jump(900, 0.1), jump(3000, 0.2), jump(3100, 0.7, true)],
      },
    });

    expect(await tracker.leave()).toMatchObject({ engaged_ms: 2000, lcp: 1801, inp: 120, cls: 0.2 });
    expect(tracker.beacons).toHaveLength(1);
    expect(tracker.requests).toHaveLength(1);
  });

  it('ends a group of jumps after 5 seconds', async () => {
    const jumps = Array.from({ length: 10 }, (_, index) => jump(1000 + index * 900, 0.01));
    const tracker = runTracker({ measured: { ...paint(), 'layout-shift': jumps } });

    expect(await tracker.leave()).toMatchObject({ cls: 0.06 });
  });

  it('sends only what the browser can measure', async () => {
    const without = await runTracker().leave();
    expect(without).not.toHaveProperty('lcp');
    expect(without).not.toHaveProperty('cls');

    // No jump is a good result, and no click is none.
    const still = await runTracker({
      measured: { ...paint(), 'layout-shift': [], event: [], 'first-input': [] },
    }).leave();
    expect(still.cls).toBe(0);
    expect(still).not.toHaveProperty('inp');

    // Nothing was shown yet, so the page could not jump.
    const empty = await runTracker({ measured: { 'largest-contentful-paint': [], 'layout-shift': [] } }).leave();
    expect(empty).not.toHaveProperty('cls');
  });

  it('leaves one slow answer in 50 out', async () => {
    const event = [click(1, 700), click(2, 300), click(3, 200)];

    expect(await runTracker({ measured: { event: [...event] }, interactionCount: 49 }).leave()).toMatchObject({
      inp: 700,
    });
    expect(await runTracker({ measured: { event: [...event] }, interactionCount: 50 }).leave()).toMatchObject({
      inp: 300,
    });
    expect(await runTracker({ measured: { event: [...event] }, interactionCount: 900 }).leave()).toMatchObject({
      inp: 200,
    });

    // The browser tells only its number about a fast answer, so nothing new arrives here.
    const tracker = runTracker({ measured: { event: [...event] }, interactionCount: 49 });
    expect(await tracker.leave()).toMatchObject({ inp: 700 });
    tracker.performance.interactionCount = 50;
    tracker.document.visibilityState = 'visible';
    tracker.fire('document:visibilitychange');
    expect(await tracker.leave()).toMatchObject({ inp: 300 });
  });

  it('knows no loading time of a page that was in the background, but one of a prepared page', async () => {
    const late = () => ({ 'largest-contentful-paint': [{ startTime: 3000 }] });

    expect(await runTracker({ measured: late(), hiddenAt: 500 }).leave()).not.toHaveProperty('lcp');
    expect(await runTracker({ measured: late(), hiddenAt: 0, activationStart: 2600 }).leave()).toMatchObject({
      lcp: 400,
    });
    expect(await runTracker({ measured: late(), activationStart: 5000 }).leave()).toMatchObject({ lcp: 0 });
  });

  it('keeps the loading time when the reader comes back, and goes on with clicks', async () => {
    const tracker = runTracker({ measured: { 'largest-contentful-paint': [{ startTime: 1000 }], event: [] } });
    await tracker.leave();
    tracker.document.visibilityState = 'visible';
    tracker.fire('document:visibilitychange');
    tracker.waiting['largest-contentful-paint'].push({ startTime: 60_000 });
    tracker.waiting.event.push(click(3, 240));

    expect(await tracker.leave()).toMatchObject({ engaged_ms: 4000, lcp: 1000, inp: 240 });
  });

  it('measures only the page that the browser loaded, not the next ones of a single-page app', async () => {
    const tracker = runTracker({ measured: { 'largest-contentful-paint': [{ startTime: 1000 }], event: [] } });
    await tracker.api.last;
    vi.setSystemTime(Date.now() + 1000);
    tracker.history.pushState({}, '', '/about/');
    await nextTick();
    expect(JSON.parse(tracker.beacons[0].body)).toMatchObject({ engaged_ms: 1000, lcp: 1000 });
    expect(new Set(tracker.stopped)).toEqual(new Set(['largest-contentful-paint', 'event']));

    const about = await tracker.leave();
    expect(about.id).not.toBe(JSON.parse(tracker.beacons[0].body).id);
    expect(about).not.toHaveProperty('lcp');
  });

  it('ends with the page, also before the next one is counted and when there is nothing to send', async () => {
    const tracker = runTracker({ measured: { ...paint(), 'layout-shift': [jump(100, 0.05)] } });
    await tracker.api.last;
    vi.setSystemTime(Date.now() + 1000);
    tracker.history.pushState({}, '', '/about/');
    expect(tracker.stopped).toEqual(['largest-contentful-paint', 'layout-shift']);
    await nextTick();
    expect(JSON.parse(tracker.beacons[0].body)).toMatchObject({ cls: 0.05 });

    const manual = runTracker({ measured: { event: [] }, auto: 'false' });
    await manual.api.pageview();
    await manual.api.pageview();
    expect(manual.stopped).toEqual(['event']);
  });

  it('gives a page that the app opened itself no numbers of the page that was loaded', async () => {
    const tracker = runTracker({
      measured: { 'largest-contentful-paint': [{ startTime: 1000 }] },
      auto: 'false',
    });
    tracker.history.pushState({}, '', '/about/');
    await tracker.api.pageview();

    expect(await tracker.leave()).not.toHaveProperty('lcp');
  });

  it('sends the reading time also when the browser fails to measure', async () => {
    const tracker = runTracker({ measured: { event: [] } });
    delete (tracker.waiting as Record<string, unknown>).event;

    expect(await tracker.leave()).toMatchObject({ engaged_ms: 2000 });
  });

  it('starts when the browser is idle, or when the reader leaves before that', async () => {
    const early = runTracker({ measured: { ...paint() } });
    await early.api.last;
    expect(early.observed).toEqual([]);
    await nextTick();
    expect(early.observed).toEqual(['largest-contentful-paint']);

    // The page was visible until now, so its loading time counts.
    const tracker = runTracker({ measured: { ...paint() } });
    await Promise.resolve();
    tracker.document.visibilityState = 'hidden';
    vi.setSystemTime(Date.now() + 500);
    tracker.fire('document:visibilitychange');
    expect(JSON.parse(tracker.beacons[0].body)).toMatchObject({ engaged_ms: 500, lcp: 80, path: '/blog/first/' });
  });

  it('uses one observer, also when a click comes before the browser is idle', async () => {
    let idle!: () => void;
    const measured = { ...paint(), event: [click(1, 96)], 'layout-shift': [jump(100, 0.05)] };
    const tracker = runTracker({
      measured,
      window: {
        requestIdleCallback: (callback: () => void) => {
          idle = callback;
        },
      },
    });
    await tracker.api.last;
    await nextTick();
    expect(tracker.observed).toEqual([]);

    tracker.fire('document:pointerdown');
    idle();
    expect(tracker.deliver).toHaveLength(1);
    expect(tracker.observed).toHaveLength(3);

    // What the browser delivers counts once, together with what still waits at the end.
    tracker.deliver[0]();
    tracker.waiting['layout-shift'].push(jump(200, 0.02));
    expect(await tracker.leave()).toMatchObject({ lcp: 80, inp: 96, cls: 0.07 });
  });

  it('keeps the other numbers when the browser cannot measure one', async () => {
    const measured = () => ({ ...paint(), 'layout-shift': [jump(100, 0.05)] });
    const partly = await runTracker({ measured: measured(), unobservable: 'layout-shift' }).leave();
    expect(partly).toMatchObject({ lcp: 80 });
    expect(partly).not.toHaveProperty('cls');
    expect(await runTracker({ measured: measured(), noNavigation: true }).leave()).toMatchObject({
      lcp: 80,
      cls: 0.05,
    });
  });

  it('does not change the numbers of a page that has ended', async () => {
    const clicks = [click(1, 700), click(2, 300)];
    const tracker = runTracker({ measured: { ...paint(), event: clicks }, interactionCount: 49 });
    await tracker.api.last;
    vi.setSystemTime(Date.now() + 1000);
    tracker.history.pushState({}, '', '/next/');
    tracker.performance.interactionCount = 50;
    await tracker.api.pageview();
    expect(JSON.parse(tracker.beacons[0].body)).toMatchObject({ inp: 700 });
  });

  it('reports the first page of an app when the reader goes on before the id is there', async () => {
    const tracker = runTracker({ measured: { ...paint() }, gate: () => new Promise(() => {}) });
    await nextTick();
    vi.setSystemTime(Date.now() + 800);
    tracker.history.pushState({}, '', '/next/');
    void tracker.api.pageview();
    vi.setSystemTime(Date.now() + 600);
    tracker.document.visibilityState = 'hidden';
    tracker.fire('document:visibilitychange');
    const sent = tracker.beacons.map(({ body }) => JSON.parse(body));
    expect(sent.find(({ path }) => path === '/blog/first/')).toMatchObject({ engaged_ms: 800, lcp: 80 });
    expect(sent.find(({ path }) => path === '/next/')).toMatchObject({ engaged_ms: 600 });
  });
});
