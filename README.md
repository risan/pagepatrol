# PagePatrol

Web analytics and error tracking in one small program, for your own websites and apps, on your own server.

- **Traffic:** views, visitors, sources, countries, devices, reading time, likes and button clicks. No cookies.
- **Errors:** errors of your apps, grouped into issues, with source maps, releases, alerts by email, and a watch on
  scheduled jobs.
- **One dashboard** for both, on a computer and on a phone.
- **AI assistants** such as Claude can read the numbers and the errors at `/mcp`.

It is one binary of a few megabytes and one SQLite file. It needs no other program, and only a few megabytes of memory.
It takes over from two earlier apps that ran on Cloudflare: PagePulse and Ooops!. Their addresses and their data
formats still work, so a website or an app only changes the host name.

## Start

```sh
scripts/build-web.sh        # the dashboard, needs Node
scripts/build-release.sh    # the static binary, needs Rust and Zig

export PAGEPATROL_DATA_DIR=./dev-data
target/x86_64-unknown-linux-musl/release/pagepatrol set-password
target/x86_64-unknown-linux-musl/release/pagepatrol serve
```

Open <http://127.0.0.1:8090/dashboard>, log in, and add a website under **Sites**. It shows the script for your pages and
the setup for the errors of your app.

## More

- [Send the errors of an app](docs/client.md), with source maps and scheduled jobs
- [Install it on a server](docs/setup.md), with a Cloudflare Tunnel or a reverse proxy
- [How it is built, and how the memory stays small](docs/architecture.md)

## Development

```sh
cargo test                                      # all tests; none of them uses the network
cargo clippy --all-targets -- -D warnings
(cd web && npm test)
(cd client && npm ci && npm test)
scripts/measure.sh                              # the memory of the release binary, with made-up data
```
