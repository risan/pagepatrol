# Progress

- All slices are merged into `main`. The project was called pagepulse-rs until 2026-12-27.
- External review `pagepulse-rs-main-317d7c26/f132c7` (Codex): clean, 25 of 27 findings fixed.
- The old apps and PagePatrol gave the same answers to 160 requests, with the same stored rows. The two scripts for that
  are gone since PR #9, because the move is done. Known and kept: half an emoji is stored as one replacement character,
  not three.
- `scripts/measure.sh` with 200,000 events (AC4): 1.3 MB of own memory after the start, 3.1 MB at rest after heavy use,
  12.4 MB during the largest report. A 12-month report takes 3 to 4 s at that size on a busy computer, a 7-day one 0.1
  to 0.2 s. Building SQLite with `opt-level = 3` made no measurable difference in the release build, and adds 0.5 MB.
- Runs in the container `public-apps` (CT 103) on `127.0.0.1:8083`, public at `https://patrol.risanb.com` through the
  tunnel `public-apps`.
- The website is online since 2026-12-27 at `https://pagepatrol.risanb.com` (Worker `pagepatrol-website`). It is published
  by hand: `npm run build`, then `npx cf --profile risan deploy ./dist` in `website/`, with `CLOUDFLARE_ACCOUNT_ID` set.
- Since 2026-12-28 all websites send only to PagePatrol, and the full history of PagePulse and Ooops! is imported. The old
  apps stay online with their data (`stats.risanb.com`, `errors.risanb.com`). They are still offered to the public, so they
  may get updates.
- 2026-12-29: new homepage design and icon, yellow dashboard header, one chart color per subject (PR #4, squash `0266060`).
  Website and app are both live. Review `pagepatrol-worktree-homepage-patch-eb421062/433601` (Codex): clean, 14 of 16 fixed.
  The database copy is `/var/lib/pagepatrol/before-2026-12-29-design.db`. The change has no migration.
- Decision of the owner, 2026-12-29: Cloudflare Web Analytics stays on for the whole zone `risanb.com`, next to PagePatrol,
  so that the numbers of both can be compared.
- 2026-12-29: one chart color per subject everywhere (PR #5, squash `c59574b`), website and app live. The
  owner knows that the homepage has no automatic browser tests.
- 2026-12-30: review of everything (PR #9, squash `9fc15b1`): bugs, faster reports, tests, dependencies, new look and texts
  of the docs. Then PR #10 (`cb36e4e`, code in the docs without scripts) and PR #11 (`1abe206`, error client 0.7.2). All
  live, without a migration. The reviews of Codex are clean. On the server, `/usr/local/bin/pagepatrol.prev` is always the
  version before the live one, and `/var/lib/pagepatrol/before-2026-12-30-follow-ups.db` is the database copy from before PR #11.
- 2026-12-30: the nine websites with the error client have 0.7.2, in `src/vendor/pagepatrol` (Reksadana: `src/lib/vendor/`).
  Their build secret is still `OOOPS_UPLOAD_TOKEN`, so each build hands it to `publishMaps` as `PAGEPATROL_UPLOAD_TOKEN`.
  Without that, the build only warns, and the source maps are missing. PagePulse has it too, still in
  `web/vendor/ooops`, because its public guide names that folder. The app itself (`stats.risanb.com`) still reports its
  errors to `errors.risanb.com`, so its client must be exported with that address.
- 2026-12-30: the header became a sidebar (a bar at the bottom on a phone), and the Traffic report has five pages that share
  one answer of the server: Overview, Pages, Engagement, Sources and Visitors (PR #13, squash `8af75f6`). The database copy
  from before it is `/var/lib/pagepatrol/before-2026-12-30-sidebar.db`.
- 2026-12-30: uptime checks, and a homepage that shows them (PR #16, squash `ce81d99`). App and website are live. The first
  migration, `schema/002.sql`, only adds. The version before works with it, so going back needs no restore: build and install the app from
  `3e76e01`, and publish `website/` from it too. The database copy
  from before it is `/var/lib/pagepatrol/before-2026-12-30-uptime.db`. Codex reviewed it in three rounds: 39 findings, 34 fixed.
- 2026-12-30: page speed from real visitors (LCP, INP, CLS): the page **Speed**, and a line in the weekly email. The script
  sends the numbers with the reading time. It has 2.9 KB, and the build fails above 3,000 bytes. `schema/003.sql` only adds
  columns, and the version before works with it. In a test page there was no measurable difference between the old and the new script.
  PR #18, squash `88c4667`, app and website are live. The database copy from before it is
  `/var/lib/pagepatrol/before-2026-12-30-speed.db`. The version before was tested on an updated database.
- 2026-12-31: second look at the page speed. In Chromium, Firefox and WebKit the numbers are the same as those of Google's
  `web-vitals` 6.2.3 (ten kinds of visits). Review: Codex, `pagepatrol-worktree-speed-review-80ea99ef/463387`, 10 findings.
  The review of PR #18 is `pagepatrol-worktree-page-speed-37c10086/958cab`. The script now also reports a reader who leaves before the server answered. About
  two of three views never send a reading time: nearly all are direct visits of Chrome on Windows, which look like bots.
- Decision of the owner, 2026-12-30: uptime checks are off until the owner chooses a website. They stay off for the owner's own
  websites, because these are static Cloudflare Workers.
- The server knows the client of an app only from its errors and job check-ins, and takes the newest one of 30 days. So a
  site with a new client keeps the mark on **Sites** until its next report, or until the old ones are 30 days old.
- 2027-01-01: second review of everything: a 12-month report needs about 18% less processor time (the same 103 answers as before), small bugs in the script, the
  dashboard and the error client (0.7.3), and tests that take seconds. The nine websites still have client 0.7.2. No migration.
  Review: Codex, `pagepatrol-worktree-audit-d84b6be5/ccd381`, 7 findings, 6 fixed (PR #21).
- Known limits: TypeScript stays on 6 in `web/` and `website/`
  until vue-tsc and @astrojs/check support 7.
