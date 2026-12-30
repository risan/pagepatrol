# PagePatrol in Rust

Goal: one small binary that does web analytics (PagePulse) and error tracking (Ooops!), with one dashboard, on the
owner's own server instead of Cloudflare's free plan. It shares a tiny container with other programs, so memory is the
main constraint.

Risk: high (login, concurrency, public endpoints).

The two old apps stay as they are and keep running. They are the specification:
`~/projects/code/pagepulse` and `~/projects/code/ooops`, read only.

## Criteria

- AC1 Public addresses, request bodies, answers and status codes are those of the old apps, so a website or app only
  changes the host name. Proven by the ported tests in `tests/suite/`, and once by a comparison with the old code.
- AC2 The dashboard, its API and `/mcp` are closed without the owner's login. Proven by `tests/suite/auth.rs`, `tests/suite/mcp.rs`.
- AC3 One dashboard in the look of PagePulse has every page of both apps. Proven by screenshots and `web` tests.
- AC4 At rest after real use the process has at most 6 MB of its own (anonymous) memory, and at most 16 MB while a
  large report runs. Proven by `scripts/measure.sh` with 200,000 events.
- AC5 A crash or a full disk does not damage the data, and one bad request does not stop the others. Proven by tests in
  `src/db.rs` and `tests/`.
- AC6 The scheduled work (alerts, late jobs, cleanup, weekly email, spikes, salts, backup) runs once per period.
  Proven by tests with the fake clock and mailer.

## Decisions (all by the agent)

- One database with the old tables (`schema/001.sql`). `projects.site_id` links the errors of an app to its website.
  Adding a site makes its error project too. Apps without a website stay possible.
- SQLite on one connection on the main thread for short work; a report gets its own thread and connection, one at a time.
- Login: one owner password and a session cookie, instead of Cloudflare Access. The same password approves AI assistants.
- Left out: everything about Cloudflare quotas (`DAILY_WRITE_BUDGET`, `rows_written`, budget emails, D1 limits), R2,
  Workers, Access. Kept: the caps of each project, the storage limit, retention.
- Emails go over SMTP.
- Light theme only, as PagePulse has no dark one.
- Out of scope: more than one user, moving the live data, retiring the old apps.

## How it fits together

- `src/app.rs` `App` is shared by everything. Use `app.now()`, never the system clock. `app.mailer.send`.
- `app.db.write(|tx| …)` for a change, `app.db.get(|c| …)` for a lookup by key, `app.db.report(|c| …).await` for
  anything that reads many rows. Use `prepare_cached` only if you add a bound; there is no statement cache feature.
- `src/http.rs`: `Answer`, `ok`, `error`, `json`, `cors`, `client_ip`, `Query`, `same_origin`.
- `src/server.rs` mounts `traffic::{public_routes, admin_routes}` and `errors::{public_routes, upload_routes,
  admin_routes}`, checks the login, sets `no-store`, and calls the scheduled functions. Keep these names and signatures.
- Client address and place: `http::client_ip`, and the headers `cf-ipcountry`, `cf-ipcity`. No header, no place.
- `tests/suite/common.rs`: `owner()`, `TestApp`, a clock that the test moves, a fake mailer. No test reaches the network.

## Rules for the code

- Port behavior and SQL, not structure. The SQL is SQLite already: take it over as it is where you can.
- Memory first. Stream rows, do not collect what can be large, no global caches without a fixed small bound, no
  background threads, no `regex` crate (write the few matchers by hand and test them with the old tests' samples).
- No new dependency without a strong reason; name it in the report.
- Braces on all control flow, an empty line after a block, comments only for a why that the code cannot show.
  `cargo fmt`, `cargo clippy --all-targets -- -D warnings`.
- Simplest readable code. No option nobody asked for, no abstraction before a second caller.
- Port the old tests that check behavior a user or client sees, through HTTP where possible. Skip tests of Workers, D1,
  Access and quotas.
- Commit messages have no `Co-Authored-By` and no `Claude-Session` line.

## Slices

1. `traffic` branch: `src/traffic/**`, `tests/suite/traffic_*.rs`.
2. `errors` branch: `src/errors/**`, `tests/suite/errors_*.rs`.
3. `web` branch: `web/**`, `scripts/build-web.sh`.
4. `main`: MCP, commands, import, deploy, docs, joining the parts.

## Dashboard API (the seam between the slices)

- `GET /dashboard/api/me` → `{public_url, time_zone}`; 401 on any path means "log in". `POST /dashboard/api/login`
  `{password}` → 200, 401 wrong, 429 wait, 503 no password set, always `{error}` when not 200. `POST …/logout`.
- Traffic: the old `/dashboard/api/{sites,sites/activity,pages,live,breakdown}`, unchanged.
- Errors: the old `/api/admin/X` is now `/dashboard/api/errors/X`, same bodies and answers, for `analytics`, `usage`,
  `projects`, `projects/:id`, `jobs`, `issues`, `issues/:id`, `source-maps`. Changes:
  - each project also has `site_id` (string or null);
  - `usage` has no `budget`, `counts_only_at`, `rows_written`, `system_rows_written`; it has `db_bytes` and
    `max_db_bytes`, and keeps `items`, `daily_item_cap`, `dropped` for each project;
  - `me` does not exist (use the one above).
  - Upload tokens change with `PATCH projects/:id` and `{create_upload_token|rotate_upload_token|revoke_upload_token:
    true}`, as in the old code; the answer has `upload_token` once.
  - `POST projects` accepts an optional `site_id`: 404 for an unknown or removed site, 409 when it has a project.
- `POST /dashboard/api/sites` also creates the linked project. `traffic` calls
  `crate::errors::project_for_site(tx: &rusqlite::Transaction, site_id: &str, name: &str, now: i64) -> rusqlite::Result<()>`
  in the same transaction as the site. It does nothing when the site has a project. A taken name gets the domain, then
  a number, added. An unlinked project whose `address` is this domain is linked instead of making a new one.
  The `errors` slice writes it; the stub in `src/errors/mod.rs` is there so that `traffic` compiles.
- Removing a site keeps its project, as its traffic data is kept too.

## Pages

One header: brand, site picker, `Traffic`, `Errors`, `Jobs`, `Sites`, log out. The picker's choice stays when moving
between Traffic and Errors. It lists the websites and also the apps without a website (these open Errors).

- `/dashboard` traffic report, as in PagePulse. `/dashboard/errors` the issue list with the event chart and totals on top
  (Ooops' Analytics and Issues in one page), `/dashboard/errors/:id` one issue, `/dashboard/jobs`.
- `/dashboard/sites`: websites and apps in one list, each with its tracking script, its error client setup (key, upload
  token, source maps), its settings, and today's error usage. The database size is a small line below the list.
- `/dashboard/assistants`: how to connect an AI assistant to `<public_url>/mcp`. Linked from Sites, not in the header.
- `/dashboard/login`.
