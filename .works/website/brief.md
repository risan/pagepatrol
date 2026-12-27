# The website of PagePatrol

Goal: `https://pagepatrol.risanb.com`, the homepage and guides of PagePatrol. It takes the place of the homepages of its
two forerunners, PagePulse (`~/projects/code/pagepulse/website`) and Ooops! (`~/projects/code/ooops/site`).
The app itself is at `https://patrol.risanb.com`.

Risk: normal. The user approves the design from screenshots before anything goes online.

## Criteria

- AC1 One page tells a visitor in the first screen that this is analytics and error tracking for their own websites, in one
  small program on their own server. Traffic and errors get equal room. Proven by screenshots at 1440 and 390 pixels wide.
- AC2 It has the look of the PagePulse homepage (type, soft colors, `Field`, working demo in HTML, no pictures of a
  dashboard), with an own mark and own share picture. It must read as PagePatrol, not as PagePulse with an extra section.
- AC3 Guides under `/docs/`, made from `README.md` and `docs/*.md` of this repo: start, tracking, errors in apps (exists:
  `docs/client.md`), scheduled jobs, dashboard, AI assistants, metrics and privacy, HTTP API, server setup (exists:
  `docs/setup.md`). Port the text of the old guides, and check every fact against the code of this repo: this is a Rust
  program with SQLite and a password, not a Worker with D1 and Cloudflare Access.
- AC4 `docs/tracking.md` has the headings `Button clicks` and `Missing pages`: the dashboard links to `#button-clicks` and
  `#missing-pages`. The two links in `web/src/traffic/{ButtonClicks,MissingPages}.vue` and the one in
  `src/traffic/public_page.rs` move to `https://pagepatrol.risanb.com/`.
- AC5 `npm run build` in `website/` passes `astro check` and `scripts/check-links.mjs` (all links, one tracker tag per page).

## Decisions

- Copy the Astro website of PagePulse to `website/` and change it. Worker name `pagepatrol-website`, domain
  `pagepatrol.risanb.com`, in `cloudflare.config.ts`.
- The website counts its own visits: `https://patrol.risanb.com/script.js`, `data-site="pagepatrol.risanb.com"`.
- Tracker names: `pagePatrol.like()`, event `pagepatrol:pageview`, `data-pagepatrol-click`, `?pagepatrol=ignore`,
  `<meta name="pagepatrol:slug">`. The old names still work; say so once, in the tracking guide.
- Only facts that the repo proves: binary 7.8 MB, about 3 MB of memory at rest, at most 12.3 MB in the largest report with
  200,000 views. No invented customers, quotes or numbers. Demo data is made up, and the page says so.
- Out of scope: publishing, DNS, changes to the old repos (read only), and how the program works.
- Text: short sentences, common words, no idioms.
