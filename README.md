# PagePatrol

Web analytics, uptime checks and error tracking in one small program, for your own websites and apps, on your own server.

- **Traffic:** views, visitors, sources, countries, devices, reading time, page speed, likes and button clicks. No
  cookies.
- **Errors:** errors of your apps, grouped into issues, with source maps, releases, alerts by email, and a watch on
  scheduled jobs.
- **Uptime:** a check once a minute of the websites that you choose, with an email when one is down.
- **One dashboard** for all of it, on a computer and on a phone.
- **AI assistants** such as Claude can read the numbers and the errors at `/mcp`.

It is one binary of a few megabytes and one SQLite file. It needs no other program, and only a few megabytes of memory.
It takes over from two earlier apps that ran on Cloudflare: PagePulse and Ooops!. Their addresses and their data
formats still work, so a website or an app only changes the host name.

## Start

PagePatrol runs on your own server. You build it once, and copy one file there. You need:

- a Linux server for x86_64, such as a small virtual machine or container;
- [Node 24](https://nodejs.org), [Rust](https://rustup.rs) and [Zig](https://ziglang.org) on your computer, to build it;
- an HTTPS address for the server, such as `stats.example.com`.

### 1. Build it

Run these in the folder of the source code. The first one builds the dashboard, the second one the program:

```sh
scripts/build-web.sh
scripts/build-release.sh
```

### 2. Try it on your computer

```sh
export PAGEPATROL_DATA_DIR=./dev-data
target/x86_64-unknown-linux-musl/release/pagepatrol set-password
target/x86_64-unknown-linux-musl/release/pagepatrol serve
```

Open <http://127.0.0.1:8090/dashboard> and log in. Then follow [Server setup](docs/setup.md) to put it on your server.

### 3. Add your website

Choose **Sites**, then **Add site**, and enter the domain. The dashboard shows the script for your pages. Put it in the
`<head>` of every page:

```html
<script defer src="https://stats.example.com/script.js" data-site="example.com"></script>
```

Open your real website once, and its first visitor is in the report. The script counts nothing on `localhost`. More in
[Tracking](docs/tracking.md).

### 4. Report the errors of your app

The setup on the **Sites** page also has the steps for errors. You copy a small client into your app, and start it with
your key:

```js
import { init } from "./vendor/pagepatrol/index.js";

init({
  endpoint: "https://stats.example.com/api/ingest",
  key: "<public key>",
});
```

More in [Errors in apps](docs/client.md).

## Guides

- [Tracking](docs/tracking.md): the script, button clicks, missing pages, campaigns, and likes
- [Errors in apps](docs/client.md): the error client and source maps
- [Scheduled jobs](docs/jobs.md): an email when a job does not run
- [Uptime](docs/uptime.md): an email when a website is down
- [Dashboard](docs/dashboard.md): periods, filters, and issues
- [AI assistants](docs/mcp.md): ask Claude or ChatGPT about your websites
- [Metrics and privacy](docs/metrics.md): what each number means, and what is stored
- [HTTP API](docs/api.md): every address for your own code
- [Server setup](docs/setup.md): install, emails, updates, and backups
- [How it is built](docs/architecture.md): the parts, and how the memory stays small

## Development

```sh
cargo test                                      # all tests; none of them uses the network
cargo clippy --all-targets -- -D warnings
(cd web && npm test)
(cd client && npm ci && npm test)
scripts/measure.sh                              # the memory of the release binary, with made-up data
```
