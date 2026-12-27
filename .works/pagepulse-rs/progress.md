# Progress

- Foundation, errors (slice 1) and traffic (slice 2) are merged into `main`; all tests pass and clippy is clean.
- `scripts/parity.mjs`: 63 requests, no difference from the old PagePulse.
- `scripts/measure.sh` with 200,000 events in a year (AC4): 1.3 MB of own memory after the start, 2.9 MB at rest after
  heavy use, 12.3 MB during the largest report. A 12-month report takes about 9 s of CPU time at that size, a 7-day one
  under 1 s on a busy PC. SQLite with `opt-level = 3` changes nothing.
- Next: merge `web` (slice 3), the external review, then the test in the container `public-apps`.
