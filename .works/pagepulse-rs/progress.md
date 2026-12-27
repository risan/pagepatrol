# Progress

- All slices are merged into `main`. There is no GitHub repository yet.
- External review `pagepulse-rs-main-317d7c26/f132c7` (Codex): clean, 25 of 27 findings fixed.
- `scripts/parity.mjs`: 83 requests, `scripts/parity-errors.mjs`: 77 requests and the stored rows. No difference from the
  old apps. Known and kept: half an emoji is stored as one replacement character, not three.
- `scripts/measure.sh` with 200,000 events (AC4): 1.3 MB of own memory after the start, 2.9 MB at rest after heavy use,
  12.3 MB during the largest report. A 12-month report takes about 8 s at that size, a 7-day one half a second.
- Runs as a test in the container `public-apps` (CT 103) on `127.0.0.1:8083`, with an empty database.
  Public at `https://pulse.risanb.com` through the tunnel `public-apps`, for a test.
- Next, each after a yes of the owner: a GitHub repository, then the live data and the websites.
