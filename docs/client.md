# Errors in apps

The error client sends the errors of a website, a Node.js program or a Cloudflare Worker to PagePatrol. It never throws
into your app.

## Add it to your app

**1. Copy the client into your app.** It is not on npm. Run this in the folder of PagePatrol, and commit the new files
with your app. Run it again to update: **Sites** marks the apps that sent reports only from an old client.

```sh
cd client && npm ci
npm run export -- https://stats.example.com /path/to/app/src/vendor/pagepatrol
```

**2. Start it** before the rest of your code. The key is under **Sites**, in the setup of the app:

```js
import { init } from "./vendor/pagepatrol/index.js";

init({
  endpoint: "https://stats.example.com/api/ingest",
  key: "<public key>",
  release: "1.4.0",
  environment: "production",
});
```

From now on it reports every error that your code does not handle. In a Worker, use the
[client for Workers](#cloudflare-workers). In Vue, add [two lines more](#vue).

> [!NOTE]
> The key is public: it can be in the code of a website, because it cannot read anything. But whoever has it can send
> errors and [job reports](jobs.md), and use up the daily limit of the app.

## Report something yourself

```js
import { addBreadcrumb, captureException, captureMessage, flush } from "./vendor/pagepatrol/index.js";

try {
  addBreadcrumb("Starting checkout", "cart");
  checkout();
} catch (error) {
  captureException(error, { tags: { page: "checkout" }, extra: { cartId } });
}

captureMessage("Payment provider slow", "warning");
await flush(); // sends now, not at the next interval
```

The last argument of `captureException` and `captureMessage` can have:

| Option | Meaning |
| :--- | :--- |
| `level` | `error`, `warning` or `info`. Only for `captureException` |
| `tags`, `extra` | Your own details. Each is left out when its JSON is over 4 KB |
| `fingerprint` | A text or a list of texts. Events with the same one belong to one issue |

An error with a [`cause`](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Error/cause),
or an `AggregateError`, also shows the errors behind it: up to 5. A cause that is a plain object is sent as its first 10
simple fields, so keep personal data out of them.

## Options of `init`

| Option | Default | Meaning |
| :--- | :--- | :--- |
| `endpoint`, `key` | | Required |
| `release` | none | The version of your app, up to 200 characters. Needed for [source maps](#source-maps) |
| `environment` | none | Where the app runs. See [Environments](#environments) |
| `skipEnvironments` | `["development", "dev", "local", "test"]` | `init` does nothing in these |
| `captureUnhandled` | `true` | Reports the errors that your code does not handle |
| `captureConsole` | `false` | Also reports `console.error` and `console.warn` |
| `captureNoise` | `false` | Also reports [errors that are not yours](#errors-that-are-not-yours) |
| `ignore` | none | Your own list of [errors to leave out](#errors-that-are-not-yours) |
| `redact` | `false` | [Hides private text](#private-text) |
| `breadcrumbs` | `true` | Keeps the [last steps](#the-last-steps) before an error |
| `captureDisplay` | `true` | Sends the size of the window and the screen |
| `flushInterval` | `30000` | Milliseconds between two sends |

## Environments

Give each place where the app runs its own name. In the environments of `skipEnvironments`, the client does nothing, and
says so in the console. An app without an `environment` always sends.

| App | `environment` |
| :--- | :--- |
| Vite | `import.meta.env.MODE` |
| Node.js | `process.env.NODE_ENV` |
| Website, not from `localhost` | `globalThis.location?.hostname === "localhost" ? "development" : "production"` |
| Website, only from the live address | `globalThis.location?.hostname === "www.example.com" ? "production" : "development"` |

Your own list replaces the default one. For example, this also skips a staging site:

```js
skipEnvironments: ["development", "dev", "local", "test", "staging"]
```

The dashboard can filter issues by environment. An issue remembers its first 10, and its counts include all of them.

## Vue

In production, Vue only writes the errors of your components to the console. Pass them to the browser, and the client sees
them. Do this before you mount the app:

```js
if (import.meta.env.PROD) {
  app.config.errorHandler = (error) => reportError(error);
}
```

**In Astro**, put this in the file of the
[`appEntrypoint`](https://docs.astro.build/en/guides/integrations-guide/vue/#appentrypoint) option of `@astrojs/vue`, with
`import.meta.env.PROD && !import.meta.env.SSR` as the condition. Without the second part, a broken page would not stop
the build. Do not import the client in that file: your components would not start when it cannot be downloaded.

Astro also hides the errors of a component that cannot start. Report them where you call `init`:

```js
addEventListener("astro:hydration-error", ({ detail }) => captureException(detail.error));
```

## Cloudflare Workers

Do not call `init` in a Worker. Use `worker.js` from the same folder:

```js
import { workerClient } from "./vendor/pagepatrol/worker.js";

const errors = workerClient({
  endpoint: "https://stats.example.com/api/ingest",
  key: "<public key>",
  release: "1.4.2",
  environment: "production",
});

export default errors.watch({
  async fetch(request, env, context) {
    try {
      await sendMail(env);
    } catch (error) {
      errors.captureException(error, context, { tags: { part: "mail" } });
    }

    return new Response("ok");
  },
});
```

- `watch(handler)` reports what `fetch`, `scheduled`, `queue` and `email` throw, and throws it again. It takes the object
  that a Worker exports, not a class.
- `captureException(error, context, options)` and `captureMessage(message, context, level, options)` report what you
  handle yourself. The `context` keeps the Worker running until the error is sent. Where you have none, pass
  `{ waitUntil }` from `cloudflare:workers`.
- `checkIn(name, minutes, context)` reports the run of a [scheduled job](jobs.md).

> [!WARNING]
> A local run uses the same code. Give `environment` or `key` a value that only the deployed Worker has. And log your
> errors too: each one is sent once, and is lost when PagePatrol does not answer.

## Errors that are not yours

In a browser, the client leaves out errors that nobody handled and that you cannot fix:

- errors that come only from a browser extension;
- `Script error.`, which is all that a browser says about a script of another website;
- `ResizeObserver loop` messages, which are harmless.

Add your own to `ignore`. A text must be a part of `<type>: <message>`, such as `TypeError: x is undefined`, and an
expression must match it. For `captureMessage`, it is the message alone.

```js
import { STALE_FILES, init } from "./vendor/pagepatrol/index.js";

init({
  // ...
  ignore: ["NotAllowedError", /^Error: quota/i, STALE_FILES],
});
```

`STALE_FILES` matches a file of your app that could not be loaded. This happens in a tab from before a deploy, because its
files are gone. But a broken deploy causes it too, so the client does not ignore it by itself.

## Private text

An error message can hold what a visitor typed. With `redact: true`, the client changes the text before it sends it:

| Text | Becomes |
| :--- | :--- |
| From the first quote in a message to the last one | `<text>` |
| A word with a slash | `<url>` |
| An email address | `<email>` |
| A number | `<n>` |
| An object that is not an error | `[object]` |

- In a stack, only the function, file, line and column stay. Source maps still work, except for a script whose address
  needs the part after `?`.
- In the paths of pages and requests, it removes email addresses, numbers, and parts with a space, a quote, or a letter
  outside English.
- Messages of the browser keep the names from your code, as in `Cannot read properties of undefined (reading 'price')`.

> [!WARNING]
> It cannot know that a word without quotes is private, as in `Could not load Bob`. And it sends `tags` and `extra` as
> they are.

## The last steps

An issue shows up to 15 steps from before the error: opened paths, clicks, failed requests and console warnings. Of a
click, only the kind of element is kept, and of a warning, only that there was one. Queries, typed values, headers and
texts are never in these steps. Paths can hold personal data, so set `breadcrumbs: false` where they do.

In Node.js there are only the steps that you add with `addBreadcrumb`.

## Source maps

With source maps, a stack trace shows your own files and lines. The source code inside the maps is never sent.

1. Let the build write hidden maps, for example with `build.sourcemap: "hidden"` in Vite.
2. Create an upload token under **Sites**. Save it as the secret `PAGEPATROL_UPLOAD_TOKEN` of the production build only,
   because preview builds run code from any branch.
3. Upload the maps after each build, and delete them, so that they never become public.

Each build needs a release of its own, such as the commit, and the app and the upload must use the same one. In Vite, give
it to `init` as `release: import.meta.env.VITE_RELEASE`.

**In Cloudflare Workers Builds**, `publishMaps` does step 3. It uploads in a build of `main`, and deletes the maps in every
build. Its release is the first 7 characters of the commit, so set the same one for the build:

```sh
VITE_RELEASE=$(echo $WORKERS_CI_COMMIT_SHA | cut -c1-7) npm run build && node upload-maps.mjs
```

```js
// upload-maps.mjs
import { publishMaps } from "./src/vendor/pagepatrol/upload-maps.mjs";

await publishMaps("dist");
```

**In any other build**, choose the release yourself:

```sh
export VITE_RELEASE=$(git rev-parse --short=7 HEAD)
npm run build && node upload-maps.mjs
```

```js
// upload-maps.mjs
import { deleteMaps, uploadMaps } from "./src/vendor/pagepatrol/upload-maps.mjs";

try {
  await uploadMaps(process.env.PAGEPATROL_UPLOAD_TOKEN, process.env.VITE_RELEASE, "dist");
} finally {
  await deleteMaps("dist");
}
```

When the folder is not the root of the website, add its path: `publishMaps("dist", { prefix: "/shop/" })`, or `"/shop/"` as
the fourth argument of `uploadMaps`.

A map can have 1.5 MB, and a release 300 files and 6 MB. PagePatrol keeps up to 3 releases of each app, and always the
newest one. A stored map never changes: another one for the same release and file is refused.

## How errors become issues

Events with the same type and the same place in the code are one issue. Without a stack, the message decides. Numbers, IDs
and the build hashes in file names do not count, so a new build does not make new issues.

In minified code, the message counts too, because short names such as `a` and `b` say nothing. When your messages hold
other changing text, pass a `fingerprint`, or each text becomes its own issue.

An issue keeps the details of 3 events, the newest ones. It stores at most one in an hour, and also the one that opens it
again. The count goes on for all.

## When the client sends

- It collects events, and sends them every 30 seconds, when the page is hidden, and when you call `client.close()`.
  `client` is what `init` returns. With `captureUnhandled: false`, it does not send when the page is hidden: call `flush`.
- When the server does not answer, it keeps the counts and tries again after 5 seconds to 5 minutes. When the app is over
  its daily limit, it waits until the next UTC day. A page or program that ends in that time loses what it holds.
- Events that the server refuses as wrong are dropped.
- It holds up to 100 different issues at a time, and sends up to 200 different ones for each page, or each day in a
  program that keeps running.
- **In Node.js**, it sends an error that nobody handles, waits for 2 seconds at most, prints it, and exits with code 1, as
  Node.js would. When your app has its own handler, that one decides.
