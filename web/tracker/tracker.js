// Served as a standalone, minified /script.js. Never block the host page or its router.
// Keep pending measurements with their own view across SPA navigations.
(function () {
  try {
    var script = document.currentScript;
    if (!script) {
      return;
    }

    var site = script.getAttribute('data-site');
    if (!site) {
      console.warn('PagePatrol: the script tag needs data-site');
      return;
    }

    var origin = new URL(script.src).origin;
    var host = location.hostname;
    var none = function () {
      return Promise.resolve(null);
    };

    // Websites made for PagePulse call it by its old name. A page that has both scripts turns that off with
    // data-legacy="false", or it could show the wrong numbers.
    var api = null;
    var publish = function (functions) {
      api = window.pagePatrol = functions;
      if (!window.cfAnalytics && script.getAttribute('data-legacy') !== 'false') {
        window.cfAnalytics = api;
      }
    };

    if (/^(localhost|127\.0\.0\.1|\[::1])$|\.local$/.test(host) || navigator.webdriver) {
      publish({ pageview: none, like: none, click: none, stats: none, last: none() });
      return;
    }

    // The site owner can turn counting off in their own browser. Nothing is stored for other readers. The choice is
    // stored under the name of PagePulse, so one that was made there still counts.
    var choice = null;
    var choices = ['pagepulse', 'pagepatrol'].filter(function (name) {
      var value = new URLSearchParams(location.search).get(name);
      var known = value === 'ignore' || value === 'count';
      choice = known ? value : choice;
      return known;
    });

    // Read for each event: the choice can change after a prerendered page was loaded. The choice in
    // the address counts even when the browser blocks storage.
    var ignored = function () {
      try {
        return (choice || localStorage.getItem('pagepulse')) === 'ignore';
      } catch {}
    };

    var json = function (path, init, view) {
      return fetch(origin + path, init)
        .then(function (response) {
          if (response.ok) {
            return response.json();
          }

          if (view) {
            view.id = null;
          }

          return null;
        })
        .catch(none);
    };

    var write = function (path, body, keepalive, view) {
      return json(
        path,
        {
          method: 'POST',
          keepalive: !!keepalive,
          headers: { 'Content-Type': 'text/plain' },
          body: JSON.stringify(body),
        },
        view,
      );
    };

    // Not counted: the same answer with the current counters. Without an id, nothing else is sent either.
    var post = function (path, body, keepalive, view) {
      return ignored()
        ? stats(body.slug).then(function (data) {
            return data && { ok: true, id: null, views: data.views, likes: data.likes };
          })
        : write(path, body, keepalive, view);
    };

    var metaSlug = function () {
      var meta =
        document.querySelector('meta[name="pagepatrol:slug"]') ||
        document.querySelector('meta[name="cf-analytics:slug"]');
      return (meta && meta.getAttribute('content')) || undefined;
    };

    var currentSlug = function () {
      return (metaSlug() || location.pathname.replace(/^\/+|\/+$/g, '') || 'index').toLowerCase();
    };

    var current = null;
    var engagedMs = 0;
    var visibleSince = null;
    var wasVisible = false;
    var maxScroll = null;
    var scrollTimer = null;

    var startClock = function () {
      visibleSince = null;
      if (document.visibilityState === 'visible') {
        visibleSince = Date.now();
        wasVisible = true;
      }
    };

    var scrollDepth = function () {
      var doc = document.documentElement || {};
      var body = document.body || {};
      var height = Math.max(doc.scrollHeight || 0, body.scrollHeight || 0);
      var view = window.innerHeight || doc.clientHeight;
      if (!(height > 0 && view > 0)) {
        return null;
      }

      var top = window.scrollY || doc.scrollTop || 0;
      return Math.min(100, Math.max(0, Math.round(((top + view) / height) * 100)));
    };

    var updateScroll = function (force) {
      if (!force && document.visibilityState !== 'visible') {
        return;
      }

      var depth = scrollDepth();
      if (depth !== null && (maxScroll === null || depth > maxScroll)) {
        maxScroll = depth;
      }
    };

    var send = function (path, payload) {
      if (ignored()) {
        return true;
      }

      try {
        if (navigator.sendBeacon) {
          return navigator.sendBeacon(origin + path, JSON.stringify(payload));
        }

        write(path, payload, true);
        return true;
      } catch {
        return false;
      }
    };

    var report = function (view) {
      // A reader can leave before the server told the id of the view, above all on a slow connection. Then the path has to
      // do. An id of null means that the view is not counted, or refused.
      if (view.pending && view.id !== null) {
        view.pending.id = view.id;
        view.pending.path = view.id ? undefined : view.path;
        if (send('/api/v1/engagement', view.pending)) {
          view.sentMs = view.pending.engaged_ms;
          view.sentScroll = view.pending.scroll_depth === undefined ? -1 : view.pending.scroll_depth;
          // Without an id it goes again when the id comes, because the server may not have found the view.
          view.pending = view.id ? null : view.pending;
        }
      }
    };

    // Page speed, with the short names of Google: lcp, inp and cls. The browser measures them for every page, so this only
    // reads them, from the entries that it kept since the page began to load. Returns a function for the newest numbers.
    var measureSpeed = function () {
      var numbers = {};
      var observer = null;
      var stopped = false;
      var began = 0;
      var hiddenAt = document.visibilityState === 'hidden' ? 0 : Infinity;
      var answers = {};
      var jumps = null;
      var sum = 0;
      var first = 0;
      var last = 0;

      var paint = function (entry) {
        // In a hidden tab the browser waits with painting, so a later time says nothing about the page.
        if (entry.startTime < hiddenAt) {
          numbers.lcp = Math.round(Math.max(0, entry.startTime - began));
        }
      };

      // One click or key can have several entries.
      var answer = function (entry) {
        var id = entry.interactionId;
        if (id) {
          answers[id] = Math.max(answers[id] || 0, entry.duration);
        }
      };

      // Jumps within a second of each other count together, for at most 5 seconds. The worst such group counts.
      var jump = function (entry) {
        // The page may move when the reader does something.
        if (entry.hadRecentInput) {
          return;
        }

        if (!sum || entry.startTime - last >= 1000 || entry.startTime - first >= 5000) {
          sum = 0;
          first = entry.startTime;
        }

        last = entry.startTime;
        sum += entry.value;
        jumps = Math.max(jumps, sum);
      };

      // The first input also when it was too fast for the list of events.
      var readers = { 'largest-contentful-paint': paint, event: answer, 'first-input': answer, 'layout-shift': jump };
      var read = function (entries) {
        entries.forEach(function (entry) {
          readers[entry.entryType](entry);
        });
      };

      var start = function () {
        if (observer) {
          return;
        }

        try {
          observer = new PerformanceObserver(function (list) {
            read(list.getEntries());
          });
          // A page that was prepared before it was opened begins when it is opened.
          began = (performance.getEntriesByType('navigation')[0] || 0).activationStart || 0;
          performance.getEntriesByType('visibility-state').forEach(function (entry) {
            if (entry.name === 'hidden' && entry.startTime >= began) {
              hiddenAt = Math.min(hiddenAt, entry.startTime);
            }
          });
          Object.keys(readers).forEach(function (type) {
            if (PerformanceObserver.supportedEntryTypes.indexOf(type) >= 0) {
              observer.observe({ type: type, buffered: true, durationThreshold: 40 });
              jumps = readers[type] === jump ? jumps || 0 : jumps;
            }
          });
        } catch {}
      };

      // The browser keeps the entries, so the measuring does not have to run while the page loads. It keeps only the slow
      // clicks and keys, so the first one starts it too.
      (window.requestIdleCallback || setTimeout)(start);
      ['pointerdown', 'keydown'].forEach(function (type) {
        document.addEventListener(type, start, { capture: true, once: true });
      });

      return function (stop) {
        if (stopped) {
          return numbers;
        }

        stopped = stop;
        start();
        // Without the speed, the reading time must still be sent.
        try {
          read(observer.takeRecords());
          if (stop) {
            observer.disconnect();
          }
        } catch {}

        var slowest = Object.values(answers).sort(function (a, b) {
          return b - a;
        });
        // On a page with many clicks and keys, one slow answer in 50 is left out, as Google does it.
        numbers.inp = slowest[Math.min(Math.floor((performance.interactionCount || 0) / 50), slowest.length - 1)];

        // A page that showed nothing did not jump, but that is no good result.
        if (jumps !== null && numbers.lcp >= 0) {
          numbers.cls = +jumps.toFixed(3);
        }

        if (document.visibilityState === 'hidden') {
          hiddenAt = 0;
        }

        return numbers;
      };
    };

    // The browser measures the page that it loaded. The next pages of a single-page app have no such numbers.
    var loadedPath = location.pathname;
    var speed = null;

    var flush = function (measureScroll) {
      if (visibleSince !== null) {
        engagedMs += Date.now() - visibleSince;
        visibleSince = null;
      }

      if (scrollTimer !== null) {
        clearTimeout(scrollTimer);
        scrollTimer = null;
      }

      if (measureScroll !== false && wasVisible) {
        updateScroll(true);
      }

      if (current && (engagedMs > current.sentMs || (maxScroll !== null && maxScroll > current.sentScroll))) {
        // The speed goes along, so it needs no request of its own.
        current.pending = Object.assign(
          {
            site: site,
            engaged_ms: engagedMs,
            scroll_depth: maxScroll === null ? undefined : maxScroll,
          },
          speed && speed(),
        );
        report(current);
      }
    };

    var lastPath = null;
    var referrer = document.referrer;

    var pageview = function () {
      var params = new URLSearchParams(location.search);
      var body = {
        site: site,
        path: location.pathname,
        slug: metaSlug(),
        referrer: referrer || undefined,
      };
      ['utm_source', 'utm_medium', 'utm_campaign', 'ref'].forEach(function (name) {
        body[name] = params.get(name) || undefined;
      });
      var slug = currentSlug();
      if (current) {
        if (speed) {
          speed(true);
        }

        // The router may already have swapped the DOM, so do not sample the previous page here.
        flush(false);
      }

      speed = !current && location.pathname === loadedPath ? measureSpeed() : null;
      var view = { path: location.pathname, sentMs: 0, sentScroll: -1 };
      current = view;
      lastPath = location.pathname;
      referrer = location.href;
      engagedMs = 0;
      wasVisible = false;
      maxScroll = null;
      startClock();

      var promise = post('/api/v1/views', body, true, view).then(function (data) {
        // Without data the browser may have cancelled the request because the reader leaves. The server can have the view.
        if (data) {
          view.id = data.id;
          report(view);
        }

        var detail = data ? { slug: slug, views: data.views, likes: data.likes } : null;
        document.dispatchEvent(new CustomEvent('pagepatrol:pageview', { detail: detail }));
        if (window.cfAnalytics === api) {
          document.dispatchEvent(new CustomEvent('cf-analytics:pageview', { detail: detail }));
        }

        return data;
      });
      api.last = promise;
      return promise;
    };

    var like = function (count, opts) {
      opts = opts || {};
      return post(
        '/api/v1/likes',
        { site: site, slug: opts.slug || metaSlug(), path: location.pathname, count: count || 1 },
        opts.keepalive,
      );
    };

    var stats = function (slug) {
      return json('/api/v1/stats?' + new URLSearchParams({ site: site, slug: slug || currentSlug() }));
    };

    // Only after a counted view, so clicks are not sent when the owner ignores their own visits.
    var sendWithView = function (path, body) {
      return api.last.then(function (data) {
        if (data && data.id) {
          body.site = site;
          body.id = data.id;
          send(path, body);
        }
      });
    };

    var click = function (name) {
      return sendWithView('/api/v1/clicks', { name: name });
    };

    // A page that the browser only prepared counts once, when somebody opens it.
    var waiting = null;
    var whenOpened = function () {
      waiting = waiting || opened.then(pageview).catch(none);
      api.last = waiting;
      return waiting;
    };

    publish({
      pageview: function () {
        return document.prerendering ? whenOpened() : pageview();
      },
      like: like,
      click: click,
      stats: stats,
      last: none(),
    });

    // Resolves at once, or when a prerendered page is opened.
    var opened = new Promise(function (resolve) {
      if (document.prerendering) {
        document.addEventListener('prerenderingchange', resolve, { once: true });
      } else {
        resolve();
      }
    });

    if (choice) {
      // Blocked storage must not keep the parameter in the address.
      opened
        .then(function () {
          localStorage.setItem('pagepulse', choice);
          // From now on another tab can change it.
          choice = null;
        })
        .catch(none)
        .then(function () {
          var url = new URL(location.href);
          choices.forEach(function (name) {
            url.searchParams.delete(name);
          });
          history.replaceState(history.state, '', url);
        })
        .catch(none);
    }

    if (script.hasAttribute('data-missing')) {
      api.pageview = api.like = api.click = none;
      opened.then(function () {
        if (!ignored()) {
          write('/api/v1/missing', { site: site, path: location.pathname, referrer: referrer || undefined }, true);
        }
      });
      return;
    }

    document.addEventListener('visibilitychange', function () {
      if (document.visibilityState === 'visible') {
        startClock();
      } else {
        flush(true);
      }
    });
    window.addEventListener(
      'load',
      function () {
        updateScroll(false);
      },
      { once: true },
    );
    window.addEventListener(
      'scroll',
      function () {
        if (scrollTimer !== null) {
          return;
        }

        scrollTimer = setTimeout(function () {
          scrollTimer = null;
          updateScroll(false);
        }, 200);
      },
      { passive: true },
    );
    window.addEventListener('pagehide', function () {
      flush(true);
    });

    var outbound = function (event) {
      try {
        if (!current || event.defaultPrevented || event.button !== (event.type === 'click' ? 0 : 1)) {
          return;
        }

        var link = event.target.closest('a[href]');
        if (!link || !/^https?:$/.test(link.protocol)) {
          return;
        }

        var domain = link.hostname.replace(/^www\./, '');
        if (!domain || domain === host.replace(/^www\./, '')) {
          return;
        }

        var repo =
          domain === 'github.com' &&
          !/^\/(account|auth|join|login|orgs|password_reset|sessions|settings|users)\//i.test(link.pathname) &&
          link.pathname.match(/^\/[a-z0-9-]{1,39}\/[\w.-]{1,100}(?=\/|$)/i);
        var destination = domain + (repo ? repo[0] : '');
        sendWithView('/api/v1/outbound', { destination: destination });
      } catch {}
    };

    if (script.getAttribute('data-outbound') !== 'false') {
      document.addEventListener('click', outbound, { passive: true });
      document.addEventListener('auxclick', outbound, { passive: true });
    }

    var named = function (event) {
      try {
        var button = event.target.closest('[data-pagepatrol-click], [data-pagepulse-click]');
        // The middle mouse button opens links, but does not press buttons.
        if (button && (event.type === 'click' || (event.button === 1 && event.target.closest('a[href]')))) {
          click(button.getAttribute('data-pagepatrol-click') || button.getAttribute('data-pagepulse-click'));
        }
      } catch {}
    };

    // In the capture phase, so a page that stops the event cannot hide the click.
    document.addEventListener('click', named, { capture: true, passive: true });
    document.addEventListener('auxclick', named, { capture: true, passive: true });

    if (script.getAttribute('data-auto') === 'false') {
      return;
    }

    var onNavigate = function () {
      // What moves from now on belongs to the next page.
      if (speed && location.pathname !== lastPath) {
        speed(true);
      }

      setTimeout(function () {
        try {
          // Until somebody opens a page that the browser only prepared, nothing counts. Then its path of that moment does.
          if (document.prerendering || location.pathname === lastPath) {
            return;
          }

          pageview();
        } catch {}
      }, 0);
    };

    var pushState = history.pushState;
    history.pushState = function () {
      var result = pushState.apply(this, arguments);
      onNavigate();
      return result;
    };
    window.addEventListener('popstate', onNavigate);

    whenOpened();
  } catch {}
})();
