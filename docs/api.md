# HTTP API

The [script tag](tracking.md) and the [error client](client.md) already use these addresses for you. Use the API for
your own code: a like button, view counts at build time, a list of popular posts, or a program in another language.

All addresses start with the address of your server, such as `https://stats.example.com`. Answers are JSON.

## Read counters

No key is needed. These work from a browser, a server, or a build script.

### One page

```bash
curl "https://stats.example.com/api/v1/stats?site=example.com&slug=blog/hello"
```

```json
{ "site": "example.com", "slug": "blog/hello", "views": 1204, "likes": 38 }
```

A page without counts answers with `0`.

### Several pages

Up to 50 [page IDs](tracking.md#page-ids), separated by commas. The answer has only the pages with counts, from the first
50 IDs.

```bash
curl "https://stats.example.com/api/v1/stats/batch?site=example.com&slugs=blog/hello,about"
```

```json
{
  "site": "example.com",
  "stats": {
    "blog/hello": { "views": 1204, "likes": 38 },
    "about": { "views": 310, "likes": 2 }
  }
}
```

Percent-encode page IDs with symbols. A raw `+` in an address means a space.

### Popular pages

Switch this on first: **Sites**, the gear button, **Public list of popular pages**. Other websites answer `403`.

```bash
curl "https://stats.example.com/api/v1/popular?site=example.com&prefix=blog/&limit=5"
```

```json
{ "site": "example.com", "pages": [{ "slug": "blog/hello", "views": 1204, "likes": 38 }] }
```

| Parameter | Meaning |
| :--- | :--- |
| `limit` | How many pages: 10 by default, at most 100 |
| `prefix` | Only page IDs that start with this text. A slash at its start does not matter |

## Send views and likes

These accept requests only from pages of the website itself: the `Origin` header must be the domain of the website, with or
without `www.`. Browsers add it for you. Send the body as JSON, with any `Content-Type`.

```js
await fetch('https://stats.example.com/api/v1/likes', {
  method: 'POST',
  body: JSON.stringify({ site: 'example.com', slug: 'blog/hello', count: 1 }),
});
```

| Route | Body | Answer |
| :--- | :--- | :--- |
| `POST /api/v1/views` | `site`, `path`, and optional `slug`, `referrer`, `utm_source`, `utm_medium`, `utm_campaign`, `ref` | `{ ok, id, views, likes }` |
| `POST /api/v1/likes` | `site`, `slug` or `path`, and optional `count` (1 to 10) | `{ ok, views, likes }` |
| `POST /api/v1/engagement` | `site`, `id` of the view (or its `path`, within a minute after the view), `engaged_ms` (up to 30 minutes), and optional `scroll_depth` (0 to 100), `lcp` and `inp` (milliseconds), `cls` | `204`, no body |
| `POST /api/v1/outbound` | `site`, `id` of the view, `destination` (hostname or `github.com/owner/repo`) | `204`, no body |
| `POST /api/v1/clicks` | `site`, `id` of the view, `name` (up to 64 characters) | `204`, no body |
| `POST /api/v1/missing` | `site`, `path`, and optional `referrer` | `204`, no body |

Some requests get a normal answer, but change nothing:

- `views` and `missing` from known bots and tools, such as `curl`, `wget`, and `python-requests`. A view then answers
  with `id: null` and `ignored: "bot"`. Likes from such programs do count.
- `engagement`, `outbound`, and `clicks` from another visitor than the view, or on another UTC day.
- Likes above 10 per visitor, page, and UTC day.

## Send errors

This is what the [error client](client.md) sends. The key is the public key of the app. Browsers can send from any
website.

```text
POST /api/ingest?key=<public key>     Content-Type: text/plain

{ "release": "1.2.3", "environment": "production", "sdk": "my-client/1.0", "age": 5000,
  "items": [{ "fp": "9f2c4a1e0b7d3c55", "level": "error", "type": "TypeError",
              "message": "x is undefined", "count": 1, "visits": 1,
              "first_ts": 1766224800000, "last_ts": 1766224800000,
              "sample": { "stack": "...", "url": "..." } }] }
```

The answer is `202` with `{ "accepted": 1 }`. It also has `dropped` when a limit of new issues dropped some.

| Body field | Meaning |
| :--- | :--- |
| `items` | Required: 1 to 50 items |
| `release`, `environment` | Optional: up to 200 characters |
| `sdk` | Optional: the name and version of your client |
| `age` | Optional: milliseconds since the page or program started |

| Item field | Meaning |
| :--- | :--- |
| `fp` | Required: 8 to 64 lowercase hex characters. Events with the same value belong to one issue |
| `level` | Required: `error`, `warning`, or `info` |
| `message` | Required: a string. The first 1,000 characters stay |
| `count` | Required: a whole number of events, 1 to 1,000,000 |
| `type` | Optional: a string, such as `TypeError` |
| `visits` | Optional: 0 to `count`, the page visits that had their first event of this kind here |
| `first_ts`, `last_ts` | Optional: milliseconds since 1970. The server keeps them within the last 24 hours |
| `sample` | Optional: an object with `stack`, `url`, and more, up to 8 KB. It is stored as you send it |

A run of a [scheduled job](jobs.md) goes to the same address, with `job` in place of `items`:

```json
{ "job": { "name": "daily digest", "every": 1440 } }
```

A body has at most 64 KB. `401` means an unknown key, `409` too many jobs, `413` a body that is too large, and `429`
a daily limit, with `Retry-After`.

## Upload source maps

For builds. Use the upload token of the app, from **Sites**.

```text
PUT /api/source-maps                    Authorization: Bearer ooops_<64 hex characters>

{ "release": "1.2.3", "asset": "/js/app.js", "map": { ... } }
```

The answer is `{ "ok": true }`. `401` means a wrong token, `409` that another map is stored for this file and release,
`413` a map that is too large, and `429` a limit.

## Limits

| Requests | Limit for each IP address |
| :--- | :--- |
| `views`, `engagement`, `outbound`, `missing` together | 120 a minute |
| `clicks` | 120 a minute |
| `likes` | 30 a minute |
| `popular` | 120 a minute |
| The [public statistics page](dashboard.md#public-statistics-page) | 120 a minute |

IPv6 addresses with the same first four groups count as one. During a flood from very many addresses, new ones can be
refused too. `stats` and `stats/batch` have no limit. A body for views and likes has at most 8 KB.

## Errors in answers

An error has a status code and a body such as `{ "error": "Unknown site" }`.

| Status | Meaning |
| :--- | :--- |
| `400` | Something in the request is missing or wrong |
| `403` | The request comes from another website, or the popular list is off |
| `404` | No such address. Under `/api/v1/`, this answer is the text `Not Found` |
| `413` | The body is too large |
| `429` | Too many requests in one minute, or a daily limit of an app is reached |

## Health check

`GET /api/v1/health` answers `{ "status": "ok", "time": "..." }`.

## Older addresses

`POST /api/views`, `POST /api/likes`, `GET /api/stats`, and `POST /api/v1/event` still work, for old websites.

## Dashboard API

The dashboard reads its data from `/dashboard/api/`. These addresses need the login of the dashboard, and can change
between versions. For your own tools, use an [AI assistant](mcp.md) or the addresses above.
