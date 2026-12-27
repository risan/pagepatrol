# Progress

- All slices are merged into `main`. The project was called pagepulse-rs until 2026-12-27.
- External review `pagepulse-rs-main-317d7c26/f132c7` (Codex): clean, 25 of 27 findings fixed.
- `scripts/parity.mjs`: 83 requests, `scripts/parity-errors.mjs`: 77 requests and the stored rows. No difference from the
  old apps. Known and kept: half an emoji is stored as one replacement character, not three.
- `scripts/measure.sh` with 200,000 events (AC4): 1.3 MB of own memory after the start, 2.9 MB at rest after heavy use,
  12.3 MB during the largest report. A 12-month report takes about 8 s at that size, a 7-day one half a second.
- Runs in the container `public-apps` (CT 103) on `127.0.0.1:8083`, public at `https://patrol.risanb.com` through the
  tunnel `public-apps`.
- Test with real visits since 2026-12-27: `reksadana.risanb.com` sends to PagePulse, Ooops! and PagePatrol. Compare the
  numbers only from the first whole day on. PagePatrol has no cities yet (the managed transform of the zone is off), no
  emails and no source maps of that site.
- The website is online since 2026-12-27 at `https://pagepatrol.risanb.com` (Worker `pagepatrol-website`). It is published
  by hand: `npm run build`, then `npx cf --profile risan deploy ./dist` in `website/`, with `CLOUDFLARE_ACCOUNT_ID` set.
- `risanb.com` takes part in the test too. The PagePatrol tag there has `data-legacy="false"`, which leaves the name
  `cfAnalytics` to PagePulse, and with it the counts that the pages show.
- Next, after a yes of the owner: move the live data and the other websites. The import needs empty tables, so it replaces what the test collected.
