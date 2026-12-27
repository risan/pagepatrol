# Pagepulse in Rust

Goal: one small binary that does web analytics (PagePulse) and error tracking (Ooops!), with one dashboard, on the
owner's own server instead of Cloudflare's free plan. It shares a tiny container with other programs, so memory is the
main constraint.

Risk: high (login, concurrency, public endpoints).

The two old apps stay as they are and keep running. They are the specification:
`~/projects/code/pagepulse` and `~/projects/code/ooops`, read only.

## Criteria

- AC1 Public addresses, request bodies, answers and status codes are those of the old apps, so a website or app only
  changes the host name. Proven by the ported tests in `tests/`, and by `scripts/parity.mjs` against the old code.
- AC2 The dashboard, its API and `/mcp` are closed without the owner's login. Proven by `tests/auth.rs`, `tests/mcp.rs`.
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
- Out of scope: more than one user, moving the live data, retiring the old apps.

## How it fits together

- `src/app.rs` `App` is shared by everything. Use `app.now()`, never the system clock. `app.mailer.send`.
- `app.db.write(|tx| …)` for a change, `app.db.get(|c| …)` for a lookup by key, `app.db.report(|c| …).await` for
  anything that reads many rows. Use `prepare_cached` only if you add a bound; there is no statement cache feature.
- `src/http.rs`: `Answer`, `ok`, `error`, `json`, `cors`, `client_ip`, `Query`, `same_origin`.
- `src/server.rs` mounts `traffic::{public_routes, admin_routes}` and `errors::{public_routes, upload_routes,
  admin_routes}`, checks the login, sets `no-store`, and calls the scheduled functions. Keep these names and signatures.
- Client address and place: `http::client_ip`, and the headers `cf-ipcountry`, `cf-ipcity`. No header, no place.
- `tests/common/mod.rs`: `owner()`, `TestApp`, a clock that the test moves, a fake mailer. No test reaches the network.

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

1. `traffic` branch: `src/traffic/**`, `tests/traffic_*.rs`.
2. `errors` branch: `src/errors/**`, `tests/errors_*.rs`.
3. `web` branch: `web/**`, `scripts/build-web.sh`.
4. `main`: MCP, commands, import, deploy, docs, joining the parts.
